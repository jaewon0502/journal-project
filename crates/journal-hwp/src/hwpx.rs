//! Reads HWPX files: a ZIP archive of XML files after KS X 6101 (OWPML).

use crate::Error;
use crate::bytes::{MAX_NODES, MAX_UNPACKED, MAX_ZONES};
use crate::model::{Caution, Cell, Line, Paragraph, Piece, Table};
use crate::number::{Level, List, Lists, Number, SYMBOL_NAME, Shape};
use crate::style::{CharStyle, Color, Fill, ParaStyle, Pen, Script};
use crate::zip::Archive;
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::{BTreeSet, HashMap};

/// Lists inside lists, such as a table in a text box in a table.
const DEEPEST_NESTING: usize = crate::hwp::DEEPEST_NESTING;

const BROKEN: Error = Error::Damaged("본문");

pub fn read(data: &[u8], pen: &mut Pen) -> Result<Vec<Vec<Paragraph>>, Error> {
    let mut archive = Archive::open(data, MAX_UNPACKED)?;
    let names: BTreeSet<_> = archive.names().map(str::to_owned).collect();
    if names.contains("mimetype") && archive.text("mimetype")?.trim() != "application/hwp+zip" {
        return Err(Error::NotHwp);
    }
    if !names.contains("Contents/content.hpf") {
        return Err(Error::NotHwp);
    }
    // Lists the encrypted files of protected and of distribution-only documents.
    if names.contains("META-INF/manifest.xml") {
        let manifest = archive.text("META-INF/manifest.xml")?;
        if parsed(&manifest)?.descendants().any(|node| name(&node) == "encryption-data") {
            return Err(Error::Encrypted);
        }
    }
    let package = archive.text("Contents/content.hpf")?;
    let (sections, others) = section_names(&parsed(&package)?, &names)?;
    for name in others {
        // A section under a name that this reader does not know would be lost.
        if is(&parsed(&archive.text(&name)?)?.root_element(), "sec") {
            return Err(Error::Unsupported("이름이 표준과 다른 본문 파일"));
        }
    }
    let header = archive.text("Contents/header.xml")?;
    let mut reader = Reader { styles: Styles::read(&parsed(&header)?)?, pen, depth: 0 };
    for name in names.iter().filter(|name| name.starts_with("Contents/masterpage")) {
        let page = archive.text(name)?;
        if parsed(&page)?.descendants().any(|node| is(&node, "t") && has_text(&node)) {
            reader.pen.cautions.add(Caution::MasterPage, 1);
        }
    }
    let mut read = Vec::new();
    for name in sections {
        let section = archive.text(&name)?;
        let section = parsed(&section)?;
        if !is(&section.root_element(), "sec") {
            return Err(BROKEN);
        }
        read.push(reader.paragraphs(section.root_element(), Fill::PAPER)?);
    }
    Ok(read)
}

fn parsed(text: &str) -> Result<Document<'_>, Error> {
    // The parser compares every two attributes of an element. Real ones have about 20.
    if text.split('<').any(|tag| tag.matches('=').count() > 500) {
        return Err(Error::TooLarge);
    }
    let options = ParsingOptions { nodes_limit: MAX_NODES, ..Default::default() };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    Document::parse_with_options(text, options).map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => Error::TooLarge,
        _ => Error::Damaged("XML"),
    })
}

/// The section files in the order in which the package lists them, and other XML files in that list.
fn section_names(package: &Document, names: &BTreeSet<String>) -> Result<(Vec<String>, Vec<String>), Error> {
    let items: HashMap<_, _> = package
        .descendants()
        .filter(|node| is(node, "item"))
        .filter_map(|item| Some((item.attribute("id")?, item.attribute("href")?)))
        .collect();
    let is_section = |name: &str| name.starts_with("Contents/section") && name.ends_with(".xml");
    let (mut sections, mut others) = (Vec::new(), Vec::new());
    for item in package.descendants().filter(|node| is(node, "itemref")) {
        let href = item.attribute("idref").and_then(|id| items.get(id)).ok_or(BROKEN)?;
        // Some programs give the path from the package file, not from the root.
        let path = if href.contains('/') { (*href).to_owned() } else { format!("Contents/{href}") };
        if is_section(&path) {
            sections.push(path);
        } else if path.ends_with(".xml") && path != "Contents/header.xml" && names.contains(&path) {
            others.push(path);
        }
    }
    let listed: BTreeSet<_> = sections.iter().map(String::as_str).collect();
    let stored: BTreeSet<_> = names.iter().map(String::as_str).filter(|name| is_section(name)).collect();
    if sections.is_empty() || listed.len() != sections.len() || listed != stored {
        return Err(BROKEN);
    }
    Ok((sections, others))
}

/// The name without its namespace, whose year differs between versions.
fn name<'a>(node: &Node<'a, '_>) -> &'a str {
    node.tag_name().name()
}

fn is(node: &Node, wanted: &str) -> bool {
    node.is_element() && name(node) == wanted
}

fn child<'a, 'i>(node: Node<'a, 'i>, wanted: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|child| is(child, wanted))
}

fn number<T: std::str::FromStr>(node: Node, attribute: &str) -> Option<T> {
    node.attribute(attribute)?.parse().ok()
}

fn has_text(node: &Node) -> bool {
    node.descendants().any(|node| node.is_text() && node.text().is_some_and(|text| !text.trim().is_empty()))
}

/// The text printed inside `node`, without its place.
fn printed(node: Node) -> String {
    let texts = node.descendants().filter(|part| is(part, "t")).flat_map(|part| part.children());
    texts.filter(Node::is_text).filter_map(|text| text.text()).collect()
}

struct Styles {
    chars: HashMap<String, CharStyle>,
    paragraphs: HashMap<String, ParaStyle>,
    fills: HashMap<String, Fill>,
    lists: Lists,
}

impl Styles {
    fn read(header: &Document) -> Result<Self, Error> {
        const BROKEN: Error = Error::Damaged("문서 설정");
        let all = |wanted: &'static str| header.descendants().filter(move |node| is(node, wanted));
        let by_id = |node: &Node| node.attribute("id").map(str::to_owned);
        let fills: HashMap<_, _> = all("borderFill")
            .map(|node| Some((by_id(&node)?, brush(node))))
            .collect::<Option<_>>()
            .ok_or(BROKEN)?;
        let fill = |node: Node| {
            node.attribute("borderFillIDRef").and_then(|id| fills.get(id)).copied().unwrap_or_default()
        };
        let char_style = |node: Node| {
            let shade = node.attribute("shadeColor").map_or(Some(Fill::None), color_fill)?;
            Some(CharStyle {
                color: color(node.attribute("textColor").unwrap_or("#000000"))??,
                fill: shade.over(fill(node)),
                size: node.attribute("height").map_or(Some(1000), |height| height.parse().ok())?,
                script: match (child(node, "supscript"), child(node, "subscript")) {
                    (Some(_), _) => Script::Super,
                    (_, Some(_)) => Script::Sub,
                    _ => Script::Normal,
                },
                // Hangul writes the odd shape 3D for text that is not struck out.
                struck: child(node, "strikeout")
                    .and_then(|line| line.attribute("shape"))
                    .is_some_and(|shape| !matches!(shape, "NONE" | "3D")),
            })
        };
        let para_style = |node: Node| {
            let list = match child(node, "heading") {
                None => List::None,
                Some(heading) => {
                    let (id, level) = (number(heading, "idRef")?, number(heading, "level")?);
                    match heading.attribute("type")? {
                        "NONE" => List::None,
                        "OUTLINE" => List::Outline(level),
                        "NUMBER" => List::Number(id, level),
                        "BULLET" => List::Bullet(id),
                        _ => return None,
                    }
                }
            };
            Some(ParaStyle { list, fill: child(node, "border").map(fill).unwrap_or_default() })
        };
        let level = |(index, node): (usize, Node)| {
            // The format refers to the levels by number, of which there are ten.
            if index >= 10 || node.attribute("level").is_some_and(|level| level != (index + 1).to_string()) {
                return None;
            }
            Some(Level {
                format: node.text().unwrap_or_default().to_owned(),
                shape: Shape::from_name(node.attribute("numFormat")?),
                start: number(node, "start")?,
            })
        };
        let numbering = |node: Node| {
            let levels = node.children().filter(|child| is(child, "paraHead")).enumerate().map(level);
            Some((number(node, "id")?, levels.collect::<Option<_>>()?))
        };
        let bullet = |node: Node| Some((number(node, "id")?, node.attribute("char")?.to_owned()));
        Ok(Self {
            chars: all("charPr")
                .map(|node| Some((by_id(&node)?, char_style(node)?)))
                .collect::<Option<_>>()
                .ok_or(BROKEN)?,
            paragraphs: all("paraPr")
                .map(|node| Some((by_id(&node)?, para_style(node)?)))
                .collect::<Option<_>>()
                .ok_or(BROKEN)?,
            lists: Lists::new(
                all("numbering").map(numbering).collect::<Option<_>>().ok_or(BROKEN)?,
                all("bullet").map(bullet).collect::<Option<_>>().ok_or(BROKEN)?,
            ),
            fills,
        })
    }

    fn fill(&self, node: Node) -> Fill {
        let id = node.attribute("borderFillIDRef");
        id.and_then(|id| self.fills.get(id)).copied().unwrap_or_default()
    }
}

/// A color such as #1A2B3C, or no color. The outer value is empty for anything else.
fn color(text: &str) -> Option<Option<Color>> {
    if text.eq_ignore_ascii_case("none") {
        return Some(None);
    }
    let digits = text.strip_prefix('#')?;
    // Eight digits start with the transparency, which is unset when it is not zero.
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Color::from_bgr(value.swap_bytes() >> 8).map(Some),
        8 if value >> 24 == 0 => Color::from_bgr(value.swap_bytes() >> 8).map(Some),
        8 => Some(None),
        _ => None,
    }
}

fn color_fill(text: &str) -> Option<Fill> {
    Some(color(text)?.map_or(Fill::None, Fill::Solid))
}

/// The fill described inside a border or a shape.
fn brush(node: Node) -> Fill {
    let Some(brush) = child(node, "fillBrush") else { return Fill::None };
    let mut kinds = brush.children().filter(Node::is_element);
    match (kinds.next(), kinds.next()) {
        (None, _) => Fill::None,
        (Some(only), None) if is(&only, "winBrush") && only.attribute("hatchStyle").is_none() => {
            only.attribute("faceColor").and_then(color_fill).unwrap_or(Fill::Other)
        }
        _ => Fill::Other,
    }
}

struct Reader<'a> {
    styles: Styles,
    pen: &'a mut Pen,
    depth: usize,
}

/// The fields that are open, with their place and the hint shown while they are empty.
type Fields = Vec<(usize, Option<String>)>;

impl Reader<'_> {
    fn descend(&mut self) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > DEEPEST_NESTING { Err(Error::TooDeep) } else { Ok(()) }
    }

    /// Read the paragraphs directly inside `list`.
    fn paragraphs(&mut self, list: Node, behind: Fill) -> Result<Vec<Paragraph>, Error> {
        self.descend()?;
        let mut read = Vec::new();
        for node in list.children().filter(Node::is_element) {
            if name(&node) != "p" {
                return Err(BROKEN);
            }
            read.push(self.paragraph(node, behind)?);
        }
        self.depth -= 1;
        Ok(read)
    }

    fn sub_list(&mut self, node: Node, behind: Fill) -> Result<Vec<Paragraph>, Error> {
        self.paragraphs(child(node, "subList").ok_or(BROKEN)?, behind)
    }

    fn paragraph(&mut self, node: Node, behind: Fill) -> Result<Paragraph, Error> {
        let style = node.attribute("paraPrIDRef").and_then(|id| self.styles.paragraphs.get(id));
        let ParaStyle { list, fill } = *style.ok_or(BROKEN)?;
        let behind = fill.over(behind);
        let mut runs = Vec::new();
        for child in node.children().filter(Node::is_element) {
            match name(&child) {
                "run" => {
                    let style = child.attribute("charPrIDRef").and_then(|id| self.styles.chars.get(id));
                    runs.push((child, *style.ok_or(BROKEN)?));
                }
                // Where Hangul broke the lines last time.
                "linesegarray" => {}
                _ => return Err(BROKEN),
            }
        }
        // The first section names the numbering that its own first paragraph may use.
        if let Some(section) = runs.iter().find_map(|(run, _)| child(*run, "secPr")) {
            self.styles.lists.outline = number(section, "outlineShapeIDRef").ok_or(BROKEN)?;
        }
        let mut line = Line::default();
        if let Some(mark) = self.styles.lists.mark(list, &mut self.pen.cautions)?
            && let Some((_, style)) = runs.first()
        {
            self.pen.write(line.text(), &mark, style, behind);
            line.text().push(' ');
        }
        let mut fields = Fields::new();
        for (run, style) in runs {
            for part in run.children().filter(Node::is_element) {
                self.part(part, &style, behind, &mut line, &mut fields)?;
            }
        }
        Ok(Paragraph { pieces: line.0 })
    }

    fn part(
        &mut self,
        node: Node,
        style: &CharStyle,
        behind: Fill,
        line: &mut Line,
        fields: &mut Fields,
    ) -> Result<(), Error> {
        let inline = || child(node, "pos").is_some_and(|place| place.attribute("treatAsChar") == Some("1"));
        match name(&node) {
            "secPr" => {}
            "t" => self.characters(node, style, behind, line)?,
            "ctrl" => {
                for control in node.children().filter(Node::is_element) {
                    self.control(control, style, behind, line, fields)?;
                }
            }
            // The same content for newer and for older programs.
            "switch" => {
                let choice = child(node, "default").or_else(|| child(node, "case")).ok_or(BROKEN)?;
                let text = printed(choice);
                if node.children().any(|other| other.is_element() && printed(other) != text) {
                    return Err(Error::Unsupported("프로그램 버전마다 다르게 저장된 부분"));
                }
                self.descend()?;
                for part in choice.children().filter(Node::is_element) {
                    self.part(part, style, behind, line, fields)?;
                }
                self.depth -= 1;
            }
            "tbl" => self.table(node, inline(), behind, line)?,
            "equation" => {
                let (above, below) = self.caption(node, behind)?;
                let script = child(node, "script").and_then(|script| script.text()).ok_or(BROKEN)?;
                self.pen.cautions.add(Caution::Equation, 1);
                let script = script.split_whitespace().collect::<Vec<_>>().join(" ");
                line.frame(above, false);
                *line.text() += &format!("[수식: {script}]");
                line.frame(below, false);
            }
            // Characters printed on top of each other.
            "compose" => {
                let inside = child(node, "composeText").and_then(|text| text.text());
                let text = inside.or_else(|| node.attribute("composeText")).ok_or(BROKEN)?;
                self.pen.write(line.text(), text, style, behind);
            }
            // A word with a small reading beside it.
            "dutmal" => {
                let text = |part| child(node, part).map(|part| part.text().unwrap_or_default()).ok_or(BROKEN);
                let text = format!("{}({})", text("mainText")?, text("subText")?);
                self.pen.write(line.text(), &text, style, behind);
            }
            _ => {
                let mut content = Vec::new();
                self.shape(node, if inline() { behind } else { Fill::Unknown }, &mut content)?;
                line.frame(content, inline());
            }
        }
        Ok(())
    }

    fn characters(
        &mut self,
        node: Node,
        style: &CharStyle,
        behind: Fill,
        line: &mut Line,
    ) -> Result<(), Error> {
        for part in node.children() {
            if part.is_text() {
                let text = part.text().unwrap_or_default().replace(['\r', '\n', '\t'], " ");
                self.pen.write(line.text(), &text, style, behind);
            } else if part.is_element() {
                match name(&part) {
                    "tab" => line.text().push('\t'),
                    "lineBreak" | "columnBreak" => line.text().push('\n'),
                    // Hangul itself writes the first spelling.
                    "hypen" | "hyphen" => self.pen.cautions.add(Caution::SoftHyphen, 1),
                    "nbSpace" | "fwSpace" => line.text().push(' '),
                    "titleMark" | "markpenBegin" | "markpenEnd" => {}
                    "insertBegin" | "insertEnd" | "deleteBegin" | "deleteEnd" => return Err(Error::Changes),
                    _ => return Err(Error::Unsupported("특수 문자")),
                }
            }
        }
        Ok(())
    }

    fn control(
        &mut self,
        node: Node,
        style: &CharStyle,
        behind: Fill,
        line: &mut Line,
        fields: &mut Fields,
    ) -> Result<(), Error> {
        match name(&node) {
            // Columns, page numbers and marks that are not part of the text.
            "colPr" | "pageNum" | "pageNumCtrl" | "pageHiding" | "newNum" | "bookmark" | "indexmark" => {}
            "fieldBegin" => {
                let kind = node.attribute("type").ok_or(BROKEN)?;
                if kind == "MEMO" {
                    self.pen.cautions.add(Caution::Memo, 1);
                }
                let hint = node
                    .descendants()
                    .find(|part| is(part, "stringParam") && part.attribute("name") == Some("Direction"))
                    .filter(|_| kind == "CLICK_HERE");
                let hint = hint.map(|hint| hint.text().unwrap_or_default().to_owned());
                if fields.len() == DEEPEST_NESTING {
                    return Err(Error::TooDeep);
                }
                fields.push((line.open_field(), hint));
            }
            "fieldEnd" => {
                if let Some((start, Some(hint))) = fields.pop()
                    && line.drop_hint(start, &hint)
                {
                    self.pen.cautions.add(Caution::Placeholder, 1);
                }
            }
            "header" => line.0.push(Piece::Header(self.sub_list(node, Fill::PAPER)?)),
            "footer" => line.0.push(Piece::Footer(self.sub_list(node, Fill::PAPER)?)),
            "footNote" | "endNote" => {
                // Unlike elsewhere, these letters are given as numbers.
                let letter = |name| number(node, name).and_then(char::from_u32);
                let shape = match (letter("userChar"), number(node, "flag").unwrap_or(0)) {
                    (Some(symbol), _) => Some(Shape::Symbol(symbol)),
                    (None, code) => Shape::from_code(code),
                };
                let after = node.attribute("suffixChar").map_or(Some(')'), |_| letter("suffixChar"));
                let mark = Number {
                    shape,
                    value: number(node, "number").ok_or(BROKEN)?,
                    before: letter("prefixChar").filter(|c| *c != '\0'),
                    after: after.filter(|c| *c != '\0' && !matches!(shape, Some(Shape::Symbol(_)))),
                };
                let (number, mut mark) = (mark.print(&mut self.pen.cautions), String::new());
                let raised = CharStyle { script: Script::Super, ..*style };
                self.pen.write(&mut mark, &number, &raised, behind);
                line.0.push(Piece::Note { mark, content: self.sub_list(node, Fill::PAPER)? });
            }
            "hiddenComment" => self.pen.cautions.add(Caution::HiddenComment, 1),
            "autoNum" => {
                if matches!(node.attribute("numType"), Some("PAGE" | "TOTAL_PAGE") | None) {
                    // Pages exist only after Hangul has laid out the document.
                    self.pen.cautions.add(Caution::PageNumber, 1);
                    return Ok(());
                }
                let format = child(node, "autoNumFormat").ok_or(BROKEN)?;
                let letter = |name| format.attribute(name).and_then(|text| text.chars().next());
                let shape = match format.attribute("type").ok_or(BROKEN)? {
                    SYMBOL_NAME => letter("userChar").map(Shape::Symbol),
                    name => Shape::from_name(name),
                };
                let value = number(node, "num").ok_or(BROKEN)?;
                let number =
                    Number { shape, value, before: letter("prefixChar"), after: letter("suffixChar") };
                let text = number.print(&mut self.pen.cautions);
                let small = format.attribute("supscript") == Some("1");
                let script = if small { Script::Super } else { style.script };
                self.pen.write(line.text(), &text, &CharStyle { script, ..*style }, behind);
            }
            _ => return Err(Error::Unsupported("조판 부호")),
        }
        Ok(())
    }

    /// The caption of an object, as what to put above and below it.
    fn caption(&mut self, node: Node, behind: Fill) -> Result<(Vec<Paragraph>, Vec<Paragraph>), Error> {
        let Some(caption) = child(node, "caption") else { return Ok(Default::default()) };
        let content = self.sub_list(caption, behind)?;
        let first = matches!(caption.attribute("side"), Some("TOP" | "LEFT"));
        Ok(if first { (content, vec![]) } else { (vec![], content) })
    }

    fn table(&mut self, node: Node, inline: bool, behind: Fill, line: &mut Line) -> Result<(), Error> {
        const BROKEN: Error = Error::Damaged("표");
        let (above, below) = self.caption(node, behind)?;
        let (rows, columns) = (number(node, "rowCnt").ok_or(BROKEN)?, number(node, "colCnt").ok_or(BROKEN)?);
        let behind = self.styles.fill(node).over(behind);
        let zones: Vec<_> = node
            .children()
            .filter(|child| is(child, "cellzoneList"))
            .flat_map(|list| list.children().filter(|child| is(child, "cellzone")))
            .collect();
        if zones.len() > MAX_ZONES {
            return Err(Error::TooLarge);
        }
        let mut cells = Vec::new();
        let in_rows = node.children().filter(|child| is(child, "tr")).flat_map(|row| row.children());
        for cell in in_rows.filter(Node::is_element) {
            let part = |part, attribute| {
                child(cell, part).and_then(|part| number::<usize>(part, attribute)).ok_or(BROKEN)
            };
            let (row, column) = (part("cellAddr", "rowAddr")?, part("cellAddr", "colAddr")?);
            let zone = zones.iter().rfind(|zone| {
                let edge = |name| number::<usize>(**zone, name);
                edge("startRowAddr").is_some_and(|start| start <= row)
                    && edge("endRowAddr").is_some_and(|end| row <= end)
                    && edge("startColAddr").is_some_and(|start| start <= column)
                    && edge("endColAddr").is_some_and(|end| column <= end)
            });
            let zone = zone.map(|zone| self.styles.fill(*zone)).unwrap_or_default();
            let behind = self.styles.fill(cell).over(zone).over(behind);
            cells.push(Cell {
                row,
                column,
                row_span: part("cellSpan", "rowSpan")?,
                column_span: part("cellSpan", "colSpan")?,
                content: self.sub_list(cell, behind)?,
            });
        }
        line.frame(above, inline);
        line.0.push(Piece::Table(Table { rows, columns, cells, inline }));
        line.frame(below, inline);
        Ok(())
    }

    /// Read the text boxes of a drawing and count what cannot be read.
    fn shape(&mut self, node: Node, behind: Fill, content: &mut Vec<Paragraph>) -> Result<(), Error> {
        let (above, below) = self.caption(node, behind)?;
        content.extend(above);
        let own = brush(node);
        let behind = own.over(behind);
        match name(&node) {
            "container" => {
                self.descend()?;
                for part in node.children().filter(|part| part.is_element() && !is(part, "caption")) {
                    if child(part, "renderingInfo").is_some() {
                        self.shape(part, own.over(Fill::Unknown), content)?;
                    } else if has_text(&part) && !is(&part, "shapeComment") {
                        return Err(Error::Unsupported("묶은 개체"));
                    }
                }
                self.depth -= 1;
            }
            "line" | "rect" | "ellipse" | "arc" | "polygon" | "curve" | "connectLine" => {
                if let Some(text) = child(node, "drawText") {
                    content.extend(self.sub_list(text, behind)?);
                }
            }
            "pic" => self.pen.cautions.add(Caution::Picture, 1),
            "ole" | "chart" | "video" => self.pen.cautions.add(Caution::Object, 1),
            "textart" => self.pen.cautions.add(Caution::WordArt, 1),
            "btn" | "radioBtn" | "checkBtn" | "comboBox" | "edit" | "listBox" | "scrollBar" => {
                self.pen.cautions.add(Caution::Form, 1);
            }
            _ => return Err(Error::Unsupported("그리기 개체")),
        }
        content.extend(below);
        Ok(())
    }
}
