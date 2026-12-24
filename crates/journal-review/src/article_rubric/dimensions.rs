//! The four questions about how an article can mislead, and the meaning of each level.

use serde::{Deserialize, Serialize};

/// One way in which an article can mislead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dimension {
    Wording,
    Framing,
    Omission,
    Standards,
}

/// The question of a dimension and the meaning of its four levels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DimensionInfo {
    pub id: Dimension,
    pub title: &'static str,
    /// Whether the dimension can be not applicable to an article.
    #[serde(rename = "allowNA")]
    pub allow_na: bool,
    pub question: &'static str,
    pub levels: [&'static str; 4],
}

pub const SEVERITY_LABELS: [&str; 4] =
    ["뚜렷한 문제를 찾지 못함", "국소적 강조", "중요한 왜곡", "핵심 결론 왜곡"];

pub const DIMENSIONS: [DimensionInfo; 4] = [
    DimensionInfo {
        id: Dimension::Wording,
        title: "표현과 발언 귀속",
        allow_na: false,
        question: "기사의 서술과 인용을 구분했는가? 원발언의 강도와 확실성을 그대로 전했는가?",
        levels: [
            "대조한 구간에서 발언 주체와 주장·의혹·확정 사실을 구분하고, 정당한 비판이나 옹호의 강도를 보존했다.",
            "일부 수식어가 원자료보다 한쪽 평가를 강조한다. 행위자와 사실관계는 식별할 수 있다.",
            "본문의 중요한 주장에 단정이나 비난을 더하거나 인용의 주체를 흐려 책임·확실성을 다르게 읽게 한다.",
            "기사의 중심 주장에 의혹을 확정 사실로 옮기거나 핵심 발언의 주체·취지를 뒤집었다.",
        ],
    },
    DimensionInfo {
        id: Dimension::Framing,
        title: "제목·도입부와 본문",
        allow_na: true,
        question: "제목이나 첫 문장만 읽었을 때와 본문을 끝까지 읽었을 때 같은 결론을 얻게 되는가?",
        levels: [
            "제목·도입과 본문이 같은 대상, 기간, 사건 단계와 확실성을 전달한다.",
            "특정 측면을 더 강조하지만 읽는 위치에 따라 주장의 적용 범위나 결론이 달라지지 않는다.",
            "중요한 조건이나 반증을 뒤로 보내 제목·도입이 본문보다 넓은 범위나 강한 결론을 제시한다.",
            "제목·도입이 본문에서 반박되거나 유보된 핵심 주장을 확정된 결론으로 내세운다.",
        ],
    },
    DimensionInfo {
        id: Dimension::Omission,
        title: "근거 선택과 맥락 누락",
        allow_na: false,
        question: "원자료의 기간·분모·예외나 신뢰할 만한 반증 중 빠진 것이 독자의 판단을 바꾸는가?",
        levels: [
            "대조한 원자료에서 핵심 판단을 바꿀 조건이나 반증이 기사에 반영돼 있다.",
            "관련 배경 일부가 빠져 강조점이 달라졌지만 원자료의 핵심 관계와 결론은 유지된다.",
            "관련 기간·분모·예외·반증 가운데 중요한 부분을 빼거나 다른 표본으로 넓혀 사안의 크기나 책임을 바꿔 보이게 한다.",
            "결론을 뒤집는 직접 자료를 제외하거나 반대 의미의 구절만 골라 중심 주장을 성립시켰다.",
        ],
    },
    DimensionInfo {
        id: Dimension::Standards,
        title: "당사자에게 적용한 검증 기준",
        allow_na: true,
        question: "비교할 만한 두 주장이나 행위를 증거 수준에 맞춰 같은 기준으로 다뤘는가?",
        levels: [
            "비교할 수 있는 주장에는 같은 검증 기준을 썼다. 보도 비중이나 판단의 차이는 원자료의 증거력 차이로 설명된다.",
            "비슷한 주장에 수식·비중을 다르게 주거나 근거가 약한 주장을 나란히 강조했지만 각각의 증거 수준은 드러난다.",
            "유사한 근거에 다른 입증 문턱을 적용하거나, 확인되지 않은 주장과 검증된 사실을 같은 무게로 제시해 중요한 차이를 흐렸다.",
            "동등한 증거에 정반대 기준을 적용하거나 이미 반증된 주장을 대등한 쟁점으로 내세워 중심 결론이나 책임 귀속이 달라졌다.",
        ],
    },
];

impl Dimension {
    pub(super) fn info(self) -> &'static DimensionInfo {
        &DIMENSIONS[self as usize]
    }
    pub(super) fn named(id: &str) -> Option<Self> {
        DIMENSIONS.iter().map(|info| info.id).find(|dimension| dimension.id() == id)
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Wording => "wording",
            Self::Framing => "framing",
            Self::Omission => "omission",
            Self::Standards => "standards",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_dimension_has_its_own_entry() {
        for info in &DIMENSIONS {
            assert_eq!(info.id.info(), info);
            assert_eq!(Dimension::named(info.id.id()), Some(info.id));
        }
        assert_eq!(Dimension::named("other"), None);
    }
}
