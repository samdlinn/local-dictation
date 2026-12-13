use super::*;
#[test]
fn preserves_numbers_and_negation() {
    assert!(validate_cleanup("do not send 15 dollars", "Send 50 dollars.[[END]]").is_err());
    assert!(validate_cleanup("do not send the report", "Do send the report.[[END]]").is_err());
}
#[test]
fn accepts_conservative_edits() {
    assert_eq!(
        validate_cleanup(
            "please send the report tomorrow",
            "Please send the report tomorrow.[[END]]"
        )
        .unwrap(),
        "Please send the report tomorrow."
    );
}
#[test]
fn rejects_truncation_and_invented_answers() {
    assert!(validate_cleanup("send the report tomorrow", "Send the report").is_err());
    assert!(validate_cleanup(
        "send the report tomorrow",
        "I would be happy to assist you with your email and schedule it for next week.[[END]]"
    )
    .is_err());
}

#[test]
fn terminal_correction() {
    assert_eq!(
        quick_edit("Let's play board games this weekend. I mean Saturday.").unwrap(),
        "Let's play board games this Saturday."
    );
    assert_eq!(
        quick_edit("meet thursday actually friday").unwrap(),
        "Meet Friday."
    );
    assert_eq!(
        quick_edit("Let's meet this weekend. I mean Saturday or Sunday."),
        None
    );
    assert_eq!(quick_edit("I mean Saturday."), None);
    assert_eq!(
        quick_edit("Send the the report.").unwrap(),
        "Send the report."
    );
}
#[test]
fn protects_meaning() {
    for (input, output) in [
        (
            "Send the report to Alex before Friday",
            "Send the report to Sam before Friday",
        ),
        ("Do not call and do not email", "Do not call and do email"),
        ("Pay -15.50 today", "Pay 15.50 today"),
        ("Send Alex to Sam", "Send Sam to Alex"),
        ("We can't go", "We can go"),
    ] {
        assert!(validate_cleanup(input, &format!("{output}[[END]]")).is_err());
    }
}
#[test]
fn accepts_lists() {
    let list = "My shopping list is:\n- Milk\n- Eggs\n- Bread";
    assert_eq!(
        validate_cleanup(
            "My shopping list is milk, eggs, and bread.",
            &format!("{list} [[END]]")
        )
        .unwrap(),
        list
    );
}

#[test]
fn leaves_negated_corrections_alone() {
    assert_eq!(quick_edit("Do not book Friday. I mean Saturday."), None);
    assert_eq!(quick_edit("Don't book Friday, actually Saturday"), None);
}
#[test]
fn retains_time_of_day() {
    assert_eq!(
        quick_edit("meet Thursday actually Friday morning").unwrap(),
        "Meet Friday morning."
    );
}
#[test]
fn rejects_model_replies() {
    assert!(validate_cleanup(
        "um can you send me the report by Friday",
        "Yes, I can send you the report by Friday. [[END]]"
    )
    .is_err());
}

#[test]
fn shared_desktop_android_cases() {
    for line in include_str!("../../../android/core/src/test/resources/dictation.tsv").lines() {
        let mut columns = line.split('\t');
        let kind = columns.next().unwrap();
        let input = columns.next().unwrap();
        let expected = columns.next().unwrap().replace("\\n", "\n");
        match kind {
            "smart" => {
                assert_eq!(
                    quick_edit(input).as_deref().unwrap_or(input),
                    expected,
                    "{input}"
                );
                assert_eq!(quick_edit(&expected), None, "second pass: {input}");
            }
            "accept" | "reject" => assert_eq!(
                validate_cleanup(input, &format!("{expected} [[END]] [end of text]")).is_ok(),
                kind == "accept",
                "{input}"
            ),
            _ => panic!("Unknown test {line}"),
        }
    }
}

#[test]
fn inference_is_reserved_for_short_unfinished_edits() {
    let input = "Let's play board games this weekend. I mean Saturday.";
    assert!(!should_enhance(input, &quick_edit(input).unwrap()));
    assert!(should_enhance("can you can you call", "can you call"));
    for s in ["[[END]]", "<|im_start|>", "a\nb", &"x".repeat(901)] {
        assert!(!should_enhance(s, s));
    }
}
