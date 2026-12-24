//! Answers recorded from the service on 2026-12-24, cut down to the fields and statute text used here.

use journal_law::{ArticleNumber, Date, Document, Error, Request, Service, read, save, search};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;

fn recorded() -> Value {
    serde_json::from_str(include_str!("answers.json")).unwrap()
}

/// `한국은행법 7`, `근로기준법 76의2 2019-07-15` or, for a whole law, `국경일에 관한 법률 all`.
fn request(typed: &str, id: Option<&str>) -> Request {
    let mut words: Vec<_> = typed.split(' ').collect();
    let date: Option<Date> = words.last().unwrap().parse().ok();
    if date.is_some() {
        words.pop();
    }
    let article = words.pop().unwrap().parse::<ArticleNumber>().ok();
    Request { name: words.join(" "), article, date, id: id.map(str::to_owned) }
}

/// The recorded answers' names for what the command asked, in order.
type Asked = RefCell<Vec<String>>;

fn service<'a>(
    answers: &'a Value,
    asked: &'a Asked,
) -> Service<impl FnMut(&str) -> Result<String, Error> + 'a> {
    Service(move |sent: &str| {
        let sent: Value = serde_json::from_str(sent).unwrap();
        assert_eq!((&sent["jsonrpc"], &sent["method"]), (&json!("2.0"), &json!("tools/call")));
        let arguments = &sent["params"]["arguments"];
        let text = |name: &str| arguments[name].as_str().unwrap_or_default().to_owned();
        let name = match sent["params"]["name"].as_str().unwrap() {
            "search_law_name" if arguments["include_history"] == true => format!("history {}", text("query")),
            "search_law_name" => format!("search {}", text("query")),
            "get_law_info" => format!("info {}", text("mst")),
            "get_law_as_of_date" => {
                format!("{} {} {}", text("mst"), text("date"), text("no")).trim().to_owned()
            }
            other => panic!("{other}"),
        };
        let page = arguments["page"].as_u64().map_or(String::new(), |page| format!(" page {page}"));
        let name = name + &page;
        asked.borrow_mut().push(name.clone());
        let answer = answers.get(&name).unwrap_or_else(|| panic!("no answer for {name}"));
        let content = json!([{"type": "text", "text": answer.to_string()}]);
        Ok(json!({"jsonrpc": "2.0", "id": sent["id"], "result": {"content": content}}).to_string())
    })
}

fn ask(answers: &Value, typed: &str, id: Option<&str>) -> Result<Document, Error> {
    let asked = Asked::default();
    read(&mut service(answers, &asked), &request(typed, id), &"2026-12-24".parse().unwrap(), |_| ())
}

fn file(answers: &Value, typed: &str, id: Option<&str>) -> Value {
    serde_json::to_value(ask(answers, typed, id).unwrap()).unwrap()
}

/// The message of a refusal.
fn refusal(answers: &Value, typed: &str, id: Option<&str>) -> String {
    ask(answers, typed, id).unwrap_err().to_string()
}

fn noted(file: &Value, words: &str) -> bool {
    file["notes"].as_array().unwrap().iter().any(|note| note.as_str().unwrap().contains(words))
}

#[test]
fn an_article_of_today_in_the_common_format() {
    let expected = json!({
        "format": "journal-document-text-v1",
        "kind": "law",
        "name": "근로기준법 제54조",
        "sha256": "",
        "extractor": concat!("journal-law ", env!("CARGO_PKG_VERSION")),
        "source": {
            "title": "근로기준법 제54조(휴게)",
            "url": "https://www.law.go.kr/법령/근로기준법/(20261210,21784,20260609)/제54조",
            "published": "2026-06-09",
            "modified": "",
            "version": "시행 2026-12-10 · 법률 제21784호",
        },
        "notes": [
            "이 법은 곧 바뀝니다. 공포됐지만 아직 시행되지 않은 개정이 3건 있고, 가장 이른 시행일은 2027-01-01입니다. 이 조문도 바뀌는지는 그날 날짜로 다시 받아 비교하세요.",
            "법령 화면에는 더 나중에 시행되는 문구가 표시 없이 섞여 있을 수 있습니다. 이 글과 다르면 화면의 부칙에서 시행일을 확인하세요.",
            "제54조만 담은 파일입니다. 다른 조와 부칙, 별표는 없습니다.",
        ],
        "text": "제54조(휴게)\n① 사용자는 근로시간이 4시간인 경우에는 30분 이상, 8시간인 경우에는 1시간 이상의 휴게시간을 근로시간 도중에 주어야 한다. 다만, 근로시간이 4시간인 경우로서 근로자가 휴게시간을 이용하지 아니할 것을 명시적으로 요청한 때에는 그러하지 아니하다. <개정 2026.6.9>\n② 휴게시간은 근로자가 자유롭게 이용할 수 있다.",
    });
    assert_eq!(file(&recorded(), "근로기준법 54", None), expected);
    // Today's date, typed or not, means the same.
    assert_eq!(file(&recorded(), "근로기준법 54 2026-12-24", None), expected);
}

#[test]
fn items_and_their_parts_keep_their_order() {
    let file = file(&recorded(), "청탁금지법 2 2027-04-14", None);
    let lines: Vec<_> = file["text"].as_str().unwrap().lines().map(|line| line.split(' ').next()).collect();
    assert_eq!(lines, ["제2조(정의)", "1.", "가.", "나.", "4."].map(Some));
    assert_eq!(file["name"], "부정청탁 및 금품등 수수의 금지에 관한 법률 제2조");
    assert!(noted(&file, "아직 시행되지 않은 법의 조문입니다. 2027-04-14에 시행될 예정이고"), "{file}");
}

#[test]
fn an_article_without_a_title_is_still_itself() {
    let mut answers = recorded();
    answers["286771 20261224 54"]["조문_원문"]["본문"] = json!("제54조 의사는 진료를 거부하지 못한다.");
    answers["286771 20261224 54"]["조문_원문"]["제목"] = json!("");
    let file = file(&answers, "근로기준법 54", None);
    assert_eq!(file["source"]["title"], "근로기준법 제54조");
}

#[test]
fn a_past_version_says_so() {
    let file = file(&recorded(), "근로기준법 76의2 2019-07-16", None);
    assert_eq!(file["source"]["version"], "시행 2019-07-16 · 법률 제16270호");
    assert!(file["text"].as_str().unwrap().ends_with("\n[본조신설 2019.1.15]"), "{file}");
    assert!(
        noted(
            &file,
            "옛 법의 조문입니다. 2019-07-16에 시행된 법에서 가져왔습니다. 이 법은 2019-11-01에 다시 바뀌었고, 지금은 2026-12-10에 시행된 법을 씁니다."
        ),
        "{file}"
    );
    assert!(noted(&file, "적용례나 경과조치가 8건 있습니다."), "{file}");
    assert!(noted(&file, "이행강제금에 관한 적용례 2021-05-18") && noted(&file, " 외 3건)"), "{file}");

    // The service does not always give the day of the next version.
    let mut answers = recorded();
    answers["286771 20190716 76의2"]["적용버전"]["다음_시행일자"] = Value::Null;
    assert!(noted(&self::file(&answers, "근로기준법 76의2 2019-07-16", None), "섞여 있을 수 있습니다."));
}

#[test]
fn a_renamed_law_keeps_the_name_of_its_day() {
    let past = file(&recorded(), "소비자보호법 3 2000-01-01", None);
    assert_eq!(past["name"], "소비자보호법 제3조");
    assert_eq!(
        past["source"]["url"],
        "https://www.law.go.kr/법령/소비자보호법/(19990406,05748,19990205)/제3조"
    );
    assert!(noted(&past, "그때 이름은 「소비자보호법」이고, 지금 이름은 「소비자기본법」입니다."), "{past}");
    // The rule's own number, `제3조(…)`, does not make it a rule about 제3조 of the law.
    assert!(noted(&past, "2건 있습니다.") && !noted(&past, "이 조 번호가 나옵니다."), "{past}");

    let mut answers = recorded();
    answers["72368 20000101 3"]["당시_법령명"] = json!("소비자 기본법");
    assert!(!noted(&file(&answers, "소비자보호법 3 2000-01-01", None), "그때 이름은"));

    let mut answers = recorded();
    let rules = &mut answers["72368 20000101 3"]["부칙_적용례_경과조치"]["발췌"];
    rules[0]["내용"] = json!("제2조(권리에 관한 적용례) 제3조의 개정규정은 이 법 시행 후부터 적용한다.");
    rules[1]["내용"] = json!(
        "제4조(다른 적용례) 「민법」 제3조, 제3조의2 및 제13조의 개정규정은 이 법 시행 후부터 적용한다."
    );
    let ruled = file(&answers, "소비자보호법 3 2000-01-01", None);
    let words = "2006-09-27에 공포된 개정(제7988호)의 부칙에 이 조 번호가 나옵니다. 제2조(권리에 관한 적용례) 제3조의 개정규정은";
    assert!(noted(&ruled, words) && noted(&ruled, "1건 더 있습니다."), "{ruled}");
    // A long answer leaves rules out, and any of them may be about this article.
    answers["72368 20000101 3"]["부칙_적용례_경과조치"]["생략"] = json!({"건수": 268, "목록": []});
    let long = file(&answers, "소비자보호법 3 2000-01-01", None);
    assert!(noted(&long, "269건 더 있습니다. 그중 268건은") && noted(&long, " 외 268건)"), "{long}");

    let present = file(&recorded(), "소비자보호법 3", None);
    assert_eq!(present["name"], "소비자기본법 제3조");
    assert!(noted(&present, "「소비자보호법」의 지금 이름은 「소비자기본법」입니다."), "{present}");
}

#[test]
fn marks_that_need_a_second_look_are_noted() {
    let election = file(&recorded(), "공직선거법 189", None);
    assert!(
        noted(&election, "헌법재판소 결정이 적혀 있습니다.")
            && noted(&election, "제189조 제1항은 헌법에 위반된다.]")
    );
    assert!(noted(&election, "표나 계산식이 있습니다."), "{election}");
    assert!(noted(&file(&recorded(), "근로기준법 55", None), "글 끝의 [시행일] 표시를 확인하세요."));

    let mut answers = recorded();
    answers["286771 20261224 54"]["조문_원문"]["제목"] = json!("휴게\n시간");
    answers["286771 20261224 54"]["조문_원문"]["참고자료"] = json!("[위헌,\r\n2020헌마1]");
    answers["286771 20261224 54"]["늦은_시행"] = json!("제1항 단서");
    answers["286771 20261224 54"]["새_항목"] = json!(1);
    answers["286771 20261224 54"]["조문_원문"]["본문"] = json!("제54조(휴게) <img src=\"x\">");
    answers["286771 20261224 54"]["조문_원문"]["시행일자"] = json!("20260701");
    answers["286771 20261224 54"]["조문_원문"]["주의"] = json!("표 테두리로 줄을 나눈 것이다.");
    let file = file(&answers, "근로기준법 54", None);
    // The page refuses a title or a note of several lines.
    assert_eq!(file["source"]["title"], "근로기준법 제54조(휴게 시간)");
    for words in [
        "([위헌, 2020헌마1])",
        "섞여 있습니다. 법령 화면에서 확인하세요. (\"제1항 단서\")",
        "(새_항목)",
        "그림으로 된 부분",
        "(2026-07-01)",
        "법제처가 붙인 주의가 있습니다. (표 테두리로 줄을 나눈 것이다.)",
    ] {
        assert!(noted(&file, words), "{words} {file}");
    }
}

#[test]
fn nothing_to_save_is_said_plainly() {
    let answers = recorded();
    for (typed, id, words) in [
        (
            "근로기준법 76의2 2019-07-15",
            None,
            "2019-01-15에 시행된 「근로기준법」에 없는 조입니다: 제76조의2.",
        ),
        ("형법 241", None, "삭제된 조입니다: 「형법」 제241조 삭제 <2016.1.6>"),
        ("근로기준법 23 1990-01-01", None, "시행일은 1997-03-13입니다."),
        (
            "노동조합법 3",
            Some("286"),
            "이미 폐지된 법령입니다: 「노동조합법」. 1997-03-01에 효력을 잃었습니다.",
        ),
    ] {
        let message = refusal(&answers, typed, id);
        assert!(message.contains(words), "{message}");
    }
}

#[test]
fn a_law_that_lapsed_is_not_called_abolished() {
    // 부동산소유권 이전등기 등에 관한 특별조치법 ends this way: its last version is an amendment.
    let mut answers = recorded();
    answers["286 19900101 3"]["마지막_시행본"]["제개정구분"] = json!("일부개정");
    let past = file(&answers, "노동조합법 3 1990-01-01", Some("286"));
    assert!(noted(&past, "1990-01-01에 효력이 있었는지는"), "{past}");
    assert!(!noted(&past, "에 폐지된 법령입니다."), "{past}");

    let mut today = answers["286 19900101 3"].clone();
    today["기준일"] = json!("20261224");
    today["적용버전"]["다음_시행일자"] = Value::Null;
    answers["286 20261224 3"] = today;
    let message = refusal(&answers, "노동조합법 3", Some("286"));
    assert!(message.starts_with("지금은 효력이 없는 법령입니다: 「노동조합법」."), "{message}");
}

#[test]
fn a_day_to_come_is_not_certain() {
    let mut answers = recorded();
    answers["72368 20270101 3"] = answers["72368 20261224 3"].clone();
    answers["72368 20270101 3"]["기준일"] = json!("20270101");
    let coming = file(&answers, "소비자보호법 3 2027-01-01", None);
    assert!(noted(&coming, "2027-01-01 전에 이 법이 다시 바뀔 수 있습니다."), "{coming}");
    assert!(!noted(&file(&answers, "소비자보호법 3", None), "다시 바뀔 수 있습니다."));
}

#[test]
fn a_name_that_fits_several_laws_is_never_settled_here() {
    let answers = recorded();
    let message = refusal(&answers, "노동조합법 3", None);
    assert!(
        message.contains(
            "\n  노동조합 및 노동관계조정법 (약칭 노동조합법) · 법률 · 시행 2026-03-10 · --id 273667"
        )
    );
    assert!(message.ends_with("\n  노동조합법 · 법률 · 1997-03-01 폐지 · --id 286"), "{message}");

    let chosen = file(&answers, "노동조합법 3 1990-01-01", Some("286"));
    assert_eq!(chosen["source"]["version"], "시행 1987-11-28 · 법률 제3966호");
    assert!(noted(&chosen, "1997-03-01에 폐지된 법령입니다."), "{chosen}");
    assert!(noted(&chosen, "부칙은 법제처가 확인하지 못했습니다."), "{chosen}");
    assert!(matches!(ask(&answers, "노동조합 3", Some("286")), Err(Error::WrongLaw(..))));

    let mut twins = recorded();
    twins["search 형법"]["결과"][0]["법령명"] = json!("형법");
    assert!(matches!(ask(&twins, "형법 241", None), Err(Error::Ambiguous(_, laws)) if laws.len() == 2));
    // One law's full name can be another's abbreviation.
    twins["search 형법"]["결과"][0]["법령명"] = json!("형의 집행에 관한 법률");
    twins["search 형법"]["결과"][0]["약칭"] = json!("형법");
    assert!(matches!(ask(&twins, "형법 241", None), Err(Error::Ambiguous(_, laws)) if laws.len() == 2));
}

#[test]
fn an_abbreviation_that_is_also_the_old_name_is_one_law() {
    let (answers, asked) = (recorded(), Asked::default());
    let today = "2026-12-24".parse().unwrap();
    let document =
        read(&mut service(&answers, &asked), &request("부정경쟁방지법 2", None), &today, |_| ()).unwrap();
    assert_eq!(document.name, "부정경쟁방지 및 영업비밀보호에 관한 법률 제2조");
    let expected = ["search 부정경쟁방지법", "history 부정경쟁방지법", "info 53240", "277201 20261224 2"];
    assert_eq!(asked.into_inner(), expected);
}

#[test]
fn unknown_names_list_only_what_resembles_them() {
    let mut answers = recorded();
    answers["search 형"] = answers["search 형법"].clone();
    answers["history 형"] = json!({"총건수": "0", "결과": []});
    let message = refusal(&answers, "형 1", None);
    assert!(
        message.contains("찾지 못했습니다: 「형」. 비슷한 이름은") && message.contains("\n  군형법 · 법률")
    );
}

#[test]
fn searches_read_every_page_or_none() {
    let mut answers = recorded();
    let row = answers["search 형법"]["결과"][0].clone();
    answers["search 세"] = json!({"총건수": "150", "결과": vec![row.clone(); 100]});
    answers["search 세 page 2"] = json!({"총건수": "150", "결과": vec![row.clone(); 50]});
    answers["search 교육법"] = json!({"총건수": "911", "결과": vec![row.clone(); 100]});
    for page in 2..=10 {
        let rows = vec![row.clone(); if page < 10 { 100 } else { 11 }];
        answers[format!("search 교육법 page {page}")] = json!({"총건수": "911", "결과": rows});
    }
    answers["search 법"] = json!({"총건수": "5000", "결과": vec![row; 100]});
    let asked = Asked::default();
    assert_eq!(search(&mut service(&answers, &asked), "세", false).unwrap().len(), 150);
    assert_eq!(asked.into_inner(), ["search 세", "search 세 page 2"]);
    let asked = Asked::default();
    assert_eq!(search(&mut service(&answers, &asked), "교육법", false).unwrap().len(), 911);
    let asked = Asked::default();
    assert!(matches!(search(&mut service(&answers, &asked), "법", false), Err(Error::TooMany(_, 5000))));
    answers["search 세 page 2"]["결과"] = json!([]);
    assert!(matches!(search(&mut service(&answers, &asked), "세", false), Err(Error::Unexpected(_))));
}

#[test]
fn old_searches_list_each_law_once() {
    let (mut answers, asked) = (recorded(), Asked::default());
    // One act in force on two days is one law. The same name enacted again is another.
    let row = |serial: &str, promulgated: &str, in_force: &str, change: &str| json!({"MST": serial, "법령명": "근로기준법", "시행일자": in_force, "공포일자": promulgated, "법령구분": "법률", "제개정": change});
    let rows = [
        row("5", "20260609", "20261210", "일부개정"),
        row("4", "19970313", "19990101", "제정"),
        row("2", "19970313", "19970313", "폐지"),
        row("3", "19970313", "19970313", "제정"),
        row("1", "19530510", "19530809", "제정"),
    ];
    answers["history 근로기준법"] = json!({"총건수": "5", "결과": rows});
    let laws = search(&mut service(&answers, &asked), "근로기준법", true).unwrap();
    assert_eq!(laws.iter().map(|row| row.serial.as_str()).collect::<Vec<_>>(), ["5", "2"]);
}

#[test]
fn a_whole_law_is_one_version_or_nothing() {
    let answers = recorded();
    let whole = file(&answers, "국경일에 관한 법률 all", None);
    assert_eq!(whole["name"], "국경일에 관한 법률");
    assert_eq!(
        whole["source"]["url"],
        "https://www.law.go.kr/법령/국경일에관한법률/(20141230,12915,20141230)"
    );
    let text = whole["text"].as_str().unwrap();
    assert!(text.starts_with("제1조(국경일의 지정) ") && text.contains("\n5. 한글날: 10월 9일\n"), "{text}");
    assert!(text.ends_with("\n\n제3조 삭제 <2014.12.30>"), "{text}");
    assert!(noted(&whole, "부칙과 별표, 장·절 제목은 없습니다."), "{whole}");

    let mut changed = recorded();
    changed["165523 20261224 2"]["적용버전"]["mst"] = json!("999999");
    let mut short = recorded();
    short["165523 20261224"]["조문수"] = json!(4);
    let mut missing = recorded();
    missing["165523 20261224 3"]["결과"] = json!("없음");
    for answers in [changed, short, missing] {
        assert!(matches!(ask(&answers, "국경일에 관한 법률 all", None), Err(Error::Unexpected(_))));
    }
    // The service lists the first 100 articles only.
    let mut long = recorded();
    long["165523 20261224"]["조문수"] = json!(130);
    assert!(matches!(ask(&long, "국경일에 관한 법률 all", None), Err(Error::TooLong(130))));
}

#[test]
fn a_lost_answer_is_asked_for_once_more() {
    let (answers, asked) = (recorded(), Asked::default());
    let today = "2026-12-24".parse().unwrap();
    for (losses, saved) in [(1, true), (2, false)] {
        let (mut good, mut count) = (service(&answers, &asked).0, 0);
        let mut failing = Service(|sent: &str| {
            count += 1;
            // The search and the list come first, then the articles.
            if (4..4 + losses).contains(&count) { Err(Error::Unreachable(Some(28))) } else { good(sent) }
        });
        let document = read(&mut failing, &request("국경일에 관한 법률 all", None), &today, |_| ());
        assert_eq!(document.is_ok(), saved);
    }
}

#[test]
fn answers_that_do_not_fit_the_question_are_refused() {
    let name = "286771 20261224 54";
    type Change = fn(&mut Value);
    let changes: [(&str, Change); 16] = [
        ("another law", |a| a["법령명"] = json!("근로기준법 시행령")),
        ("another date", |a| a["기준일"] = json!("20261223")),
        ("another article", |a| a["조문_원문"]["조문"] = json!("제54조의2")),
        ("another heading", |a| a["조문_원문"]["본문"] = json!("제54조의2(휴게)")),
        ("a version not yet in force", |a| a["적용버전"]["시행일자"] = json!("20270101")),
        ("not the present version", |a| a["현행_시행본"]["mst"] = json!("1")),
        ("no present version", |a| a["현행_시행본"] = Value::Null),
        ("no version", |a| a["적용버전"] = Value::Null),
        ("no article", |a| a["조문_원문"] = Value::Null),
        ("text in an unknown field", |a| a["조문_원문"]["항"][0]["단"] = json!("더 있는 글")),
        ("a missing text field", |a| a["조문_원문"]["항"][0] = json!({"항번호": "①"})),
        ("an unknown outcome", |a| a["결과"] = json!("보류")),
        ("a broken character", |a| a["조문_원문"]["항"][0]["내용"] = json!("① \u{0}")),
        ("an escape code", |a| a["적용버전"]["공포번호"] = json!("\u{1b}[31m21784")),
        ("an article not yet in force", |a| a["조문_원문"]["시행일자"] = json!("20270610")),
        ("a broken day", |a| a["적용버전"]["공포일자"] = json!("2026")),
    ];
    for (what, change) in changes {
        let mut answers = recorded();
        change(&mut answers[name]);
        let refused = ask(&answers, "근로기준법 54", None);
        assert!(matches!(refused, Err(Error::Unexpected(_) | Error::WrongLaw(..))), "{what}: {refused:?}");
    }
    for (field, day) in [("시행일자", "20000102"), ("다음_시행일자", "20000101")] {
        let mut answers = recorded();
        answers["72368 20000101 3"]["적용버전"][field] = json!(day);
        assert!(
            matches!(ask(&answers, "소비자보호법 3 2000-01-01", None), Err(Error::Unexpected(_))),
            "{field}"
        );
    }
    // Without the day of the next version, the present one still shows that this one is out of date.
    let mut answers = recorded();
    let old = answers["286771 20190716 76의2"].clone();
    answers["286771 20261220 76의2"] = old;
    answers["286771 20261220 76의2"]["기준일"] = json!("20261220");
    answers["286771 20261220 76의2"]["적용버전"]["다음_시행일자"] = Value::Null;
    assert!(matches!(ask(&answers, "근로기준법 76의2 2026-12-20", None), Err(Error::Unexpected(_))));
    // A law without a present version is an ended one only if the answer names its last version.
    answers["286771 20190716 76의2"]["현행_시행본"] = Value::Null;
    assert!(matches!(ask(&answers, "근로기준법 76의2 2019-07-16", None), Err(Error::Unexpected(_))));
    let mut answers = recorded();
    answers[name]["결과"] = json!("확인 불가");
    assert!(matches!(ask(&answers, "근로기준법 54", None), Err(Error::Failed)));
    answers[name]["현행_시행본"] = json!("확인 불가");
    assert!(matches!(ask(&answers, "근로기준법 54", None), Err(Error::Failed)));
}

#[test]
fn broken_envelopes_are_refused() {
    let today = "2026-12-24".parse().unwrap();
    for body in [
        "",
        "<html>점검 중입니다</html>",
        r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"x"}}"#,
        r#"{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"{\"총건수\":\"0\",\"결과\":[]}"}]}}"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{"isError":true,"content":[{"type":"text","text":"{\"총건수\":\"0\",\"결과\":[]}"}]}}"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"안내문"}]}}"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{"content":[]}}"#,
    ] {
        let refused =
            read(&mut Service(|_: &str| Ok(body.to_owned())), &request("형법 1", None), &today, |_| ());
        assert!(matches!(refused, Err(Error::Unexpected(_))), "{body}: {refused:?}");
    }
}

#[test]
fn an_existing_file_is_never_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let output = folder.path().join("근로기준법.json");
    let document = ask(&recorded(), "근로기준법 54", None).unwrap();
    save(&document, &output).unwrap();
    let saved = fs::read(&output).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&saved).unwrap(), serde_json::to_value(&document).unwrap());
    let other = ask(&recorded(), "근로기준법 55", None).unwrap();
    assert!(matches!(save(&other, &output), Err(Error::OutputExists(_))));
    assert_eq!(fs::read(&output).unwrap(), saved);
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}
