//! What both file formats are read into before the text is laid out.

use std::collections::BTreeMap;

/// A paragraph, with everything anchored in it at its place in the text.
#[derive(Default)]
pub struct Paragraph {
    pub pieces: Vec<Piece>,
}

pub enum Piece {
    Text(String),
    Table(Table),
    /// A text box or a caption. `inline` ones stand in the line like a character.
    Frame {
        content: Vec<Paragraph>,
        inline: bool,
    },
    /// A footnote or endnote and the small mark that refers to it.
    Note {
        mark: String,
        content: Vec<Paragraph>,
    },
    Header(Vec<Paragraph>),
    Footer(Vec<Paragraph>),
}

pub struct Table {
    pub rows: usize,
    pub columns: usize,
    pub cells: Vec<Cell>,
    pub inline: bool,
}

pub struct Cell {
    pub row: usize,
    pub column: usize,
    pub row_span: usize,
    pub column_span: usize,
    pub content: Vec<Paragraph>,
}

/// A paragraph under construction.
#[derive(Default)]
pub struct Line(pub Vec<Piece>);

impl Line {
    /// The text at the end, to be continued.
    pub fn text(&mut self) -> &mut String {
        if !matches!(self.0.last(), Some(Piece::Text(_))) {
            self.0.push(Piece::Text(String::new()));
        }
        match self.0.last_mut() {
            Some(Piece::Text(text)) => text,
            _ => unreachable!("a text piece was just added"),
        }
    }

    /// Anchor the text of a box or a caption here, unless there is none.
    pub fn frame(&mut self, content: Vec<Paragraph>, inline: bool) {
        if !content.is_empty() {
            self.0.push(Piece::Frame { content, inline });
        }
    }

    /// Start a form field and return its place.
    pub fn open_field(&mut self) -> usize {
        self.0.push(Piece::Text(String::new()));
        self.0.len() - 1
    }

    /// Take out the text since `start` if it is only the hint of an empty form
    /// field, which Hangul shows on the screen but does not print.
    pub fn drop_hint(&mut self, start: usize, hint: &str) -> bool {
        let shown: Option<String> = self.0[start..]
            .iter()
            .map(|piece| if let Piece::Text(text) = piece { Some(text.as_str()) } else { None })
            .collect();
        let empty = shown.is_some_and(|shown| !shown.trim().is_empty() && shown.trim() == hint.trim());
        if empty {
            self.0.truncate(start);
        }
        empty
    }
}

/// Something the editor must know, in the order in which the notes are shown.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Caution {
    Unchecked,
    Hidden,
    /// White text in a drawing, whose background is not known.
    Floating,
    Struck,
    MergedNumber,
    /// A row of numbers whose name is a paragraph in a merged cell.
    LongLabel,
    Picture,
    Object,
    WordArt,
    Form,
    Equation,
    SoftHyphen,
    Numbering,
    UnknownNumber,
    PrivateSymbol,
    NestedTable,
    PageNumber,
    Memo,
    HiddenComment,
    Placeholder,
    MasterPage,
}

#[derive(Default)]
pub struct Cautions(BTreeMap<Caution, (usize, String)>);

impl Cautions {
    pub fn add(&mut self, caution: Caution, count: usize) {
        self.0.entry(caution).or_default().0 += count;
    }

    /// Count the characters of `text` and keep its beginning to show.
    pub fn quote(&mut self, caution: Caution, text: &str) {
        const LONGEST: usize = 200;
        let (count, sample) = self.0.entry(caution).or_default();
        *count += text.chars().filter(|c| !c.is_whitespace()).count();
        if sample.ends_with('…') {
            return;
        }
        if !sample.is_empty() {
            sample.push_str(" / ");
        }
        let room = LONGEST.saturating_sub(sample.chars().count());
        sample.extend(text.trim().chars().take(room));
        if text.trim().chars().count() > room {
            sample.push('…');
        }
    }

    pub fn notes(&self) -> Vec<String> {
        self.0.iter().map(|(caution, (count, sample))| sentence(*caution, *count, sample)).collect()
    }
}

fn sentence(caution: Caution, n: usize, sample: &str) -> String {
    match caution {
        Caution::Unchecked => {
            "이 파일에는 손상을 확인할 점검값이 없습니다. 중요한 수치는 원본과 대조하세요.".into()
        }
        Caution::Hidden => format!(
            "바탕과 색이 같거나 너무 작아 보이지 않는 글자 {n}자는 본문에서 뺐습니다. 원본에서 확인하세요. “{sample}”"
        ),
        Caution::Floating => format!(
            "투명한 글상자에 든 흰 글자 {n}자를 본문에 넣었습니다. 뒤에 놓인 색에 따라 원본에서는 보이지 않을 수 있습니다. “{sample}”"
        ),
        Caution::Struck => format!("취소선이 그어진 글자 {n}자가 본문에 들어 있습니다. “{sample}”"),
        Caution::MergedNumber => format!(
            "[합친 칸]은 여러 칸에 걸친 숫자라는 표시이며 {n}곳에 있습니다. 어느 항목의 값인지 원본에서 확인하세요."
        ),
        Caution::LongLabel => format!(
            "합친 칸의 긴 글은 첫 행에만 적었습니다. 이름이 빠진 숫자 행 {n}개는 바로 위의 긴 글이 그 이름인지 원본에서 확인하세요."
        ),
        Caution::Picture => format!("그림 {n}개는 읽지 않았습니다. 그림 속 글자는 원본에서 확인하세요."),
        Caution::Object => {
            format!("차트나 다른 프로그램의 개체 {n}개는 읽지 않았습니다. 원본에서 확인하세요.")
        }
        Caution::WordArt => format!("글맵시 {n}개는 읽지 않았습니다. 원본에서 확인하세요."),
        Caution::Form => format!("입력란이나 단추 {n}개는 읽지 않았습니다. 원본에서 확인하세요."),
        Caution::Equation => {
            format!("수식 {n}개는 한글의 수식 명령어로 적었습니다. 모양은 원본에서 확인하세요.")
        }
        Caution::SoftHyphen => format!("줄 끝에서만 보이는 붙임표 {n}개는 적지 않았습니다."),
        Caution::Numbering => {
            format!(
                "자동 문단 번호 {n}개는 문서 설정으로 계산했습니다. 번호를 인용하기 전에 원본에서 확인하세요."
            )
        }
        Caution::UnknownNumber => {
            format!("자동 번호 {n}개는 모양을 알 수 없어 [번호]로 적었습니다. 원본에서 확인하세요.")
        }
        Caution::PrivateSymbol => {
            format!("한글 전용 기호 {n}자는 화면에 네모로 보일 수 있습니다. 원본에서 확인하세요.")
        }
        Caution::NestedTable => format!("칸 안에 든 표 {n}개는 그 칸이 있는 행 아래에 적었습니다."),
        Caution::PageNumber => format!("본문에 찍히는 쪽 번호 {n}곳은 비워 두었습니다."),
        Caution::Memo => format!("메모가 {n}개 있습니다. 본문에는 넣지 않았습니다."),
        Caution::HiddenComment => format!("숨은 설명이 {n}개 있습니다. 본문에는 넣지 않았습니다."),
        Caution::Placeholder => format!("채우지 않은 누름틀 {n}개의 안내문은 본문에서 뺐습니다."),
        Caution::MasterPage => "바탕쪽에 있는 글자는 본문에 넣지 않았습니다. 원본에서 확인하세요.".into(),
    }
}
