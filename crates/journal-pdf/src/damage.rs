//! Look for signs that a PDF was damaged.
//!
//! The PDF library repairs broken files and skips what it cannot read, both
//! without a warning, so the text it returns may differ from the original.

use crate::layout::text_string;
use hayro_interpret::hayro_cmap::{CMap, load_embedded};
use hayro_interpret::hayro_syntax::content::TypedIter;
use hayro_interpret::hayro_syntax::content::ops::{NonStrokeColorNamed, StrokeColorNamed, TypedInstruction};
use hayro_interpret::hayro_syntax::object::{
    Array, Dict, FromBytes, MaybeRef, Name, Number, Object, ObjectIdentifier, Rect, Stream, String,
};
use hayro_interpret::hayro_syntax::page::{Page, Resources};
use hayro_interpret::hayro_syntax::{Filter, Pdf};
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};
use std::collections::{HashMap, HashSet};
use std::iter::{from_fn, successors};
use std::rc::Rc;

const DEEPEST_NESTING: usize = 32;
/// More unpacked bytes than a font or the content of a page needs.
const LARGEST_STREAM: usize = 64 << 20;
/// More steps than a page needs. Forms that draw each other could take hours.
const MOST_OPERATORS: usize = 5_000_000;

/// Whether the cross-reference sections, every object and the page tree are intact.
pub(crate) fn file_is_sound(data: &[u8], pdf: &Pdf) -> bool {
    let objects = listed_objects(data).is_some_and(|ids| {
        ids.iter().all(|id| {
            pdf.xref().get::<Object>(*id).is_some_and(|object| match &object {
                Object::Stream(stream) if !stream_is_sound(stream) => false,
                // A stream whose data went missing. Only encryption settings look alike.
                Object::Dict(dict) if dict.contains_key("Length") && !dict.contains_key("R") => false,
                _ => refers_only_to(object, &ids),
            })
        })
    });
    let tree = || pdf.xref().get::<Dict>(pdf.xref().root_id())?.get::<Dict>("Pages");
    objects && tree().and_then(|root| count_pages(&root, 0)) == Some(pdf.pages().len())
}

fn refers_only_to(object: Object, ids: &HashSet<ObjectIdentifier>) -> bool {
    let mut pending = vec![object];
    while let Some(object) = pending.pop() {
        let dict = match &object {
            Object::Dict(dict) => Some(dict),
            Object::Stream(stream) => Some(stream.dict()),
            _ => None,
        };
        if dict.is_some_and(|dict| !has_only_entries(dict)) {
            return false;
        }
        let parts: Vec<_> = match &object {
            Object::Dict(dict) => dict.entries().map(|(_, value)| value).collect(),
            Object::Stream(stream) => stream.dict().entries().map(|(_, value)| value).collect(),
            Object::Array(array) => array.raw_iter().collect(),
            _ => vec![],
        };
        for part in parts {
            match part {
                MaybeRef::Ref(target) if !ids.contains(&target.into()) => return false,
                MaybeRef::Ref(_) => {}
                MaybeRef::NotRef(inner) => pending.push(inner),
            }
        }
    }
    true
}

/// Whether nothing lies between the keys and values of a dictionary. The library
/// skips such parts, which may be a damaged key with its value.
fn has_only_entries(dict: &Dict) -> bool {
    // macOS writes page numbers that no reader accepts into the outline of tagged text.
    if dict.get::<Name>("Type").as_deref() == Some(b"StructElem".as_slice()) {
        return true;
    }
    let inner = dict.data().strip_prefix(b"<<").and_then(|data| data.strip_suffix(b">>")).unwrap_or_default();
    let list = [b"[", inner, b"\n]"].concat();
    Array::from_bytes(&list).is_some_and(|parts| parts.raw_iter().count() == 2 * dict.len())
}

/// Read every cross-reference section and return the objects they list, or
/// `None` if a section is broken or an entry does not lead to its object.
fn listed_objects(data: &[u8]) -> Option<HashSet<ObjectIdentifier>> {
    let last = data.windows(9).rposition(|part| part == b"startxref")? + 9;
    let mut pending = vec![word(&mut data.get(last..)?)?];
    let (mut visited, mut objects) = (HashSet::new(), HashSet::new());
    while let Some(offset) = pending.pop() {
        if !visited.insert(offset) {
            return None;
        }
        let section = data.get(offset..)?.trim_ascii_start();
        let (trailer, entries) = match section.strip_prefix(b"xref") {
            Some(table) => read_table(table)?,
            None => read_stream(section)?,
        };
        for entry in entries {
            let id = match entry {
                // macOS lists unused objects at offset 0.
                Entry::At(0, _) => continue,
                Entry::At(offset, id) => {
                    // Microsoft Print to PDF points at the line break before the object.
                    let found = ObjectIdentifier::from_bytes(data.get(offset..)?.trim_ascii_start())?;
                    (found == id).then_some(id)?
                }
                Entry::Packed(id) => id,
            };
            objects.insert(id);
        }
        for key in ["Prev", "XRefStm"] {
            if trailer.contains_key(key) {
                pending.push(trailer.get::<u32>(key)? as usize);
            }
        }
    }
    Some(objects)
}

enum Entry {
    At(usize, ObjectIdentifier),
    Packed(ObjectIdentifier),
}

fn read_table(mut rest: &[u8]) -> Option<(Dict<'_>, Vec<Entry>)> {
    let mut entries = Vec::new();
    loop {
        rest = rest.trim_ascii_start();
        if let Some(trailer) = rest.strip_prefix(b"trailer") {
            return Some((Dict::from_bytes(trailer.trim_ascii_start())?, entries));
        }
        let (first, count) = (word(&mut rest)?, word::<u32>(&mut rest)?);
        for number in (first..).take(count as usize) {
            let (offset, generation) = (word(&mut rest)?, word(&mut rest)?);
            match word::<char>(&mut rest)? {
                'n' => entries.push(Entry::At(offset, ObjectIdentifier::new(number, generation))),
                'f' => {}
                _ => return None,
            }
        }
    }
}

fn word<T: std::str::FromStr>(rest: &mut &[u8]) -> Option<T> {
    let start = rest.trim_ascii_start();
    let (word, after) = start.split_at(start.iter().position(u8::is_ascii_whitespace)?);
    *rest = after;
    str::from_utf8(word).ok()?.parse().ok()
}

fn read_stream(section: &[u8]) -> Option<(Dict<'_>, Vec<Entry>)> {
    let body = section.windows(3).position(|part| part == b"obj")? + 3;
    let stream = Stream::from_bytes(section[body..].trim_ascii_start())?;
    let dict = stream.dict();
    let widths = dict.get::<[u8; 3]>("W")?.map(usize::from);
    let ranges: Vec<u32> = match dict.get::<Array>("Index") {
        Some(index) => index.iter().collect(),
        None => vec![0, dict.get("Size")?],
    };
    let numbers = ranges.as_chunks().0.iter().flat_map(|[first, count]| (*first..).take(*count as usize));
    let table = stream.decoded_data().ok()?;
    let mut rows = table.chunks_exact(widths.iter().sum::<usize>().max(1));
    let mut entries = Vec::new();
    for number in numbers {
        let mut row = rows.next()?;
        let [kind, second, third] = widths.map(|width| {
            let (field, rest) = row.split_at(width);
            row = rest;
            field.iter().fold(0, |value, byte| value << 8 | usize::from(*byte))
        });
        match if widths[0] == 0 { 1 } else { kind } {
            0 => {}
            1 => entries.push(Entry::At(second, ObjectIdentifier::new(number, third as i32))),
            2 => entries.push(Entry::Packed(ObjectIdentifier::new(number, 0))),
            _ => return None,
        }
    }
    Some((dict.clone(), entries))
}

/// Whether a stream has its stated length and decodes without errors.
fn stream_is_sound(stream: &Stream) -> bool {
    let (raw, filters) = (stream.raw_data(), stream.filters());
    let named = match stream.dict().get::<Object>("Filter") {
        Some(Object::Array(names)) => names.raw_iter().count(),
        Some(Object::Name(_)) => 1,
        _ => 0,
    };
    // Encryption adds up to 32 bytes that `raw` no longer has.
    let surplus =
        stream.dict().get::<u32>("Length").and_then(|length| (length as usize).checked_sub(raw.len()));
    let is_image = stream.dict().get::<Name>("Subtype").as_deref() == Some(b"Image".as_slice())
        || filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::DctDecode | Filter::JpxDecode | Filter::Jbig2Decode | Filter::CcittFaxDecode
            )
        });
    let has_other_filter = stream.dict().keys().any(|key| {
        key.as_str() != "Filter"
            && stream.dict().get::<Name>(&*key).is_some_and(|value| value.ends_with(b"Decode"))
    });
    // The library ignores the checksum and keeps what it could inflate.
    let size = if filters.first() == Some(&Filter::FlateDecode) { unpacked_size(&raw) } else { Some(0) };
    surplus.is_some_and(|surplus| surplus <= 32)
        && named == filters.len()
        && !has_other_filter
        && size.is_some_and(|size| is_image || size <= LARGEST_STREAM)
        && (is_image || stream.decoded_data().is_ok())
}

/// The size of zlib data once unpacked, or `None` if the data is broken.
fn unpacked_size(mut data: &[u8]) -> Option<usize> {
    let mut state = InflateState::new_boxed(DataFormat::Zlib);
    let (mut part, mut size) = ([0; 1 << 15], 0);
    loop {
        let step = inflate(&mut state, data, &mut part, MZFlush::None);
        data = &data[step.bytes_consumed..];
        size += step.bytes_written;
        match step.status {
            Ok(MZStatus::StreamEnd) => return Some(size),
            Ok(_) if step.bytes_consumed + step.bytes_written > 0 => {}
            _ => return None,
        }
    }
}

/// Count the pages below `node`, or `None` if a part of the tree is missing.
fn count_pages(node: &Dict, depth: usize) -> Option<usize> {
    match &*node.get::<Name>("Type")? {
        b"Page" => Some(1),
        b"Pages" if depth < DEEPEST_NESTING => {
            let kids = node.get::<Array>("Kids")?;
            let counts = kids.filter_iter::<Dict>().map(|kid| count_pages(&kid, depth + 1));
            let counts: Vec<_> = counts.collect::<Option<_>>()?;
            let total = counts.iter().sum();
            (counts.len() == kids.raw_iter().count() && node.get::<u32>("Count")? as usize == total)
                .then_some(total)
        }
        _ => None,
    }
}

/// Whether the interpreter can read all of a page. It skips broken parts, fonts
/// and forms it cannot find, and text in patterns and form fields, without a warning.
pub(crate) fn page_is_sound(pdf: &Pdf, page: &Page) -> bool {
    let contents = match page.raw().get::<Object>("Contents") {
        Some(Object::Stream(_)) => true,
        Some(Object::Array(parts)) => parts.raw_iter().count() == parts.filter_iter::<Stream>().count(),
        Some(_) => false,
        None => !page.raw().contains_key("Contents"),
    };
    let annotations = match page.raw().get::<Object>("Annots") {
        Some(Object::Array(all)) => all.iter::<Object>().map(|one| one.into_dict()).collect(),
        Some(Object::Null(_)) | None => Some(vec![]),
        Some(_) => None,
    };
    let root = pdf.xref().get::<Dict>(pdf.xref().root_id());
    let form = root.and_then(|root| root.get::<Dict>("AcroForm"));
    let is_outdated = form.and_then(|form| form.get::<bool>("NeedAppearances")).unwrap_or(false);
    let (resources, mut steps) = (page.resources(), MOST_OPERATORS);
    contents
        && !has_unknown_part(page.raw(), PAGE_KEYS)
        && content_is_sound(page.page_stream().unwrap_or_default(), resources, 0, None, &mut steps)
        && annotations.is_some_and(|all| {
            all.iter().all(|one| annotation_is_sound(one, resources, is_outdated, &mut steps))
        })
}

const PAGE_KEYS: &[&str] = &[
    "AF",
    "Annots",
    "ArtBox",
    "B",
    "BleedBox",
    "Contents",
    "CropBox",
    "MediaBox",
    "Metadata",
    "OutputIntents",
    "Thumb",
    "TrimBox",
    "VP",
];
const FONT_KEYS: &[&str] = &[
    "CIDToGIDMap",
    "DescendantFonts",
    "Encoding",
    "FontBBox",
    "FontMatrix",
    "ToUnicode",
    "W",
    "W2",
    "Widths",
];

const FONT_FILES: &[&str] = &["FontFile", "FontFile2", "FontFile3"];
const FONT_FILE_KEYS: &[&str] = &["FontFile", "FontFile2", "FontFile3", "CIDSet", "FontBBox"];

/// Whether a list or a stream has a key that the library ignores, which may be a
/// damaged one.
fn has_unknown_part(dict: &Dict, known: &[&str]) -> bool {
    dict.keys().any(|key| {
        !known.contains(&key.as_str())
            && matches!(dict.get::<Object>(&*key), Some(Object::Array(_) | Object::Stream(_)))
    })
}

/// Whether the text of an annotation is drawn on the page, in full and up to date.
fn annotation_is_sound(annotation: &Dict, outer: &Resources, is_outdated: bool, steps: &mut usize) -> bool {
    if annotation.get::<u32>("F").unwrap_or(0) & 0b10_0010 != 0 {
        return true;
    }
    // A field may take its value from the field above it.
    let mut fields = successors(Some(annotation.clone()), |field| field.get("Parent")).take(DEEPEST_NESTING);
    let has_value = match fields.find_map(|field| field.get::<Object>("V")) {
        Some(Object::String(text)) => text_string(text.as_bytes()).is_none_or(|text| !text.trim().is_empty()),
        Some(Object::Array(_) | Object::Stream(_)) => true,
        // Buttons and signatures have no text of their own.
        _ => false,
    };
    let kind = annotation.get::<Name>("Subtype");
    let is_note = kind.is_some_and(|kind| [b"FreeText".as_slice(), b"Stamp"].contains(&&*kind));
    match appearance(annotation) {
        Some(_) if has_value && is_outdated => false,
        Some(drawing) if has_value && !has_text(&drawing, outer, 0) => false,
        Some(drawing) => {
            annotation.get::<Rect>("Rect").is_some() && drawing_is_sound(&drawing, outer, 1, None, steps)
        }
        None => !has_value && !is_note,
    }
}

/// The drawing of an annotation, chosen as the library does.
fn appearance<'a>(annotation: &Dict<'a>) -> Option<Stream<'a>> {
    match annotation.get::<Dict>("AP")?.get::<Object>("N")? {
        Object::Stream(drawing) => Some(drawing),
        Object::Dict(states) => annotation
            .get::<Name>("AS")
            .and_then(|state| states.get::<Stream>(&*state))
            .or_else(|| states.get::<Stream>("Off")),
        _ => None,
    }
}

/// The codes of a font that have a known character, or `None` if all of them do.
type Known = Option<Rc<[bool; 256]>>;

/// An operator added to content, to see whether something before it is unclosed.
const END: &[u8] = b"JournalEnd";

/// Whether all operators can be read, with the parts they name. `font` is the
/// font in use at the start, and `steps` the number of operators still allowed.
fn content_is_sound(
    content: &[u8],
    resources: &Resources,
    depth: usize,
    font: Option<Known>,
    steps: &mut usize,
) -> bool {
    if content.windows(END.len()).any(|part| part == END) {
        return false;
    }
    let content = [content, b"\n", END].concat();
    let mut operators = TypedIter::new(&content);
    let mut checked = HashMap::new();
    let (mut font, mut saved, mut marks) = (font, vec![], 0_usize);
    while let Some(operator) = operators.next() {
        let Some(left) = steps.checked_sub(1) else {
            return false;
        };
        *steps = left;
        let sound = match operator {
            TypedInstruction::SaveState(_) => {
                saved.push(font.clone());
                true
            }
            TypedInstruction::RestoreState(_) => {
                font = saved.pop().unwrap_or(font);
                true
            }
            TypedInstruction::TextFont(named) => {
                let check =
                    || resources.get_font(named.0).filter(font_is_sound).map(|found| known_codes(&found));
                font = checked.entry(named.0.to_vec()).or_insert_with(check).clone();
                font.is_some()
            }
            // Text up to the end of a marked part may be hidden or replaced.
            TypedInstruction::BeginMarkedContent(_)
            | TypedInstruction::BeginMarkedContentWithProperties(_) => {
                marks += 1;
                true
            }
            TypedInstruction::EndMarkedContent(_) => {
                marks = marks.saturating_sub(1);
                true
            }
            TypedInstruction::NonStrokeColorNamed(NonStrokeColorNamed(_, Some(pattern)))
            | TypedInstruction::StrokeColorNamed(StrokeColorNamed(_, Some(pattern))) => {
                match resources.get_pattern(pattern) {
                    Some(Object::Stream(pattern)) => !has_text(&pattern, resources, 0),
                    _ => true,
                }
            }
            TypedInstruction::XObject(form) => resources
                .get_x_object(form.0)
                .is_some_and(|form| form_is_sound(&form, resources, depth + 1, &font, steps)),
            TypedInstruction::Fallback(name) => return **name == *END && marks == 0,
            operator => shows_known_text(&operator, font.as_ref()),
        };
        if !sound {
            return false;
        }
    }
    // The typed reader stops at the first broken path operator.
    false
}

/// Whether an operator shows only codes that `font` knows, or no text at all.
fn shows_known_text(operator: &TypedInstruction, font: Option<&Known>) -> bool {
    let is_known = |text: &String| match font {
        Some(Some(codes)) => text.as_bytes().iter().all(|code| codes[usize::from(*code)]),
        Some(None) => true,
        None => false,
    };
    match operator {
        TypedInstruction::ShowText(shown) => is_known(shown.0),
        TypedInstruction::NextLineAndShowText(shown) => is_known(shown.0),
        TypedInstruction::ShowTextWithParameters(shown) => is_known(shown.2),
        TypedInstruction::ShowTexts(shown) => {
            shown.0.iter::<Object>().all(|part| !matches!(&part, Object::String(text) if !is_known(text)))
        }
        _ => true,
    }
}

/// Whether the parts of a font that decide its characters and their places are intact.
fn font_is_sound(font: &Dict) -> bool {
    let kind = font.get::<Name>("Subtype");
    let inner = font.get::<Array>("DescendantFonts").and_then(|fonts| fonts.iter::<Dict>().next());
    let inner_kind = inner.as_ref().and_then(|inner| inner.get::<Name>("Subtype"));
    let is_composite = kind.as_deref() == Some(b"Type0".as_slice());
    let map = match font.get::<Object>("ToUnicode") {
        Some(Object::Stream(_)) => to_unicode(font).is_some(),
        Some(Object::Name(_)) => true,
        Some(_) => false,
        None => !font.contains_key("ToUnicode"),
    };
    let is_whole = |font: &Dict| {
        let file = font.get::<Dict>("FontDescriptor").unwrap_or_default();
        !has_unknown_part(font, FONT_KEYS)
            && !has_unknown_part(&file, FONT_FILE_KEYS)
            && widths_are_sound(font)
            && FONT_FILES.iter().all(|key| !file.contains_key(key) || file.get::<Stream>(key).is_some())
    };
    map && is_whole(font)
        && inner.as_ref().is_none_or(is_whole)
        && (!is_composite || inner_kind.is_some_and(|kind| kind.starts_with(b"CIDFontType")))
}

fn to_unicode(font: &Dict) -> Option<CMap> {
    CMap::parse(&font.get::<Stream>("ToUnicode")?.decoded_data().ok()?, load_embedded)
}

/// Whether the character widths have the form they should. The library uses the
/// intact ones and guesses the others, which moves text.
fn widths_are_sound(font: &Dict) -> bool {
    let numbers = |list: &Array| {
        let count = list.iter::<Number>().count();
        (count == list.raw_iter().count()).then_some(count)
    };
    let simple = match font.get::<Object>("Widths") {
        Some(Object::Array(widths)) => {
            let (first, last) = (font.get::<usize>("FirstChar"), font.get::<usize>("LastChar"));
            numbers(&widths)
                .is_some_and(|count| first.map(|first| first + count) == last.map(|last| last + 1))
                && first.is_some()
        }
        Some(_) => false,
        None => !font.contains_key("Widths"),
    };
    let composite = match font.get::<Object>("W") {
        Some(Object::Array(widths)) => {
            let mut parts = widths.iter::<Object>();
            // Either a first code and its widths, or a first code, a last code and one width.
            let mut rows = from_fn(|| {
                Some(match (parts.next()?, parts.next()) {
                    (Object::Number(_), Some(Object::Array(row))) => numbers(&row).is_some(),
                    (Object::Number(_), Some(Object::Number(_))) => {
                        matches!(parts.next(), Some(Object::Number(_)))
                    }
                    _ => false,
                })
            });
            rows.all(|is_sound| is_sound)
        }
        Some(_) => false,
        None => !font.contains_key("W"),
    };
    simple && composite
}

/// Find the codes with a known character in a font that names its glyphs by
/// code alone. The library takes the other codes for ASCII, right or wrong.
fn known_codes(font: &Dict) -> Known {
    let descriptor = font.get::<Dict>("FontDescriptor")?;
    let encoding = font.get::<Dict>("Encoding");
    let base = match &encoding {
        Some(encoding) => encoding.get::<Name>("BaseEncoding"),
        None => font.get::<Name>("Encoding"),
    };
    let is_symbolic = descriptor.get::<u32>("Flags").unwrap_or(0) & 0b10_0000 == 0;
    let has_base = base.is_some_and(|name| {
        ["WinAnsiEncoding", "MacRomanEncoding", "MacExpertEncoding", "StandardEncoding"]
            .contains(&name.as_str())
    });
    if font.get::<Name>("Subtype").as_deref() != Some(b"TrueType".as_slice())
        || !descriptor.contains_key("FontFile2")
        || !is_symbolic
        || has_base
    {
        return None;
    }
    let map = to_unicode(font);
    let mut known: [bool; 256] = std::array::from_fn(|code| {
        code == usize::from(b' ')
            || map.as_ref().is_some_and(|map| map.lookup_bf_string(code as u32).is_some())
    });
    let mut code = 0;
    let names = encoding.and_then(|encoding| encoding.get::<Array>("Differences")).unwrap_or_default();
    for part in names.iter::<Object>() {
        match part {
            Object::Number(number) => code = usize::try_from(number.as_i64()).unwrap_or(known.len()),
            _ => {
                if let Some(known) = known.get_mut(code) {
                    *known = true;
                }
                code += 1;
            }
        }
    }
    Some(Rc::new(known))
}

/// Whether a drawing shows text, also in the forms it draws.
fn has_text(drawing: &Stream, outer: &Resources, depth: usize) -> bool {
    let content = drawing.decoded_data().unwrap_or_default();
    let own = drawing.dict().get::<Dict>("Resources").map(Resources::new);
    let resources = own.as_ref().unwrap_or(outer);
    let mut operators = TypedIter::new(&content);
    while let Some(operator) = operators.next() {
        let found = match operator {
            TypedInstruction::ShowText(_)
            | TypedInstruction::ShowTexts(_)
            | TypedInstruction::NextLineAndShowText(_)
            | TypedInstruction::ShowTextWithParameters(_) => true,
            TypedInstruction::XObject(form) => resources.get_x_object(form.0).is_some_and(|form| {
                form.dict().get::<Name>("Subtype").as_deref() == Some(b"Form".as_slice())
                    // Forms are rarely nested here, so deep ones count as text.
                    && (depth == 3 || has_text(&form, resources, depth + 1))
            }),
            _ => false,
        };
        if found {
            return true;
        }
    }
    false
}

fn form_is_sound(
    form: &Stream,
    outer: &Resources,
    depth: usize,
    font: &Option<Known>,
    steps: &mut usize,
) -> bool {
    match form.dict().get::<Name>("Subtype").as_deref() {
        Some(b"Image") => true,
        Some(b"Form") if depth < DEEPEST_NESTING && form.dict().get::<[f32; 4]>("BBox").is_some() => {
            drawing_is_sound(form, outer, depth, font.clone(), steps)
        }
        _ => false,
    }
}

fn drawing_is_sound(
    drawing: &Stream,
    outer: &Resources,
    depth: usize,
    font: Option<Known>,
    steps: &mut usize,
) -> bool {
    let own = drawing.dict().get::<Dict>("Resources").map(Resources::new);
    drawing
        .decoded_data()
        .is_ok_and(|content| content_is_sound(&content, own.as_ref().unwrap_or(outer), depth, font, steps))
}
