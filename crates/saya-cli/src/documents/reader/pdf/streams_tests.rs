use super::*;

fn found(file: &[u8]) -> Vec<(Vec<u8>, Option<Vec<Filter>>)> {
    let mut all = Vec::new();
    let mut from = 0;
    while let Some(stream) = next(file, from) {
        from = stream.end;
        all.push((file[stream.start..stream.end].to_vec(), stream.filters));
    }
    all
}

#[test]
fn a_stream_ends_where_it_says_or_at_its_mark() {
    let file = b"1 0 obj <</Length 14>>stream\nab endstream c\nendstream endobj \
                 2 0 obj <</Length 999>>stream\r\nshort\nendstream endobj";
    let all = found(file);
    assert_eq!(all[0].0, b"ab endstream c");
    assert_eq!(all[1].0, b"short\n");
}

#[test]
fn filters_are_named_singly_in_a_list_or_not_here() {
    let one = |dictionary: &str| {
        let file = format!("1 0 obj <<{dictionary}>>stream\nx\nendstream");
        found(file.as_bytes()).remove(0).1
    };
    assert_eq!(one("/Filter/FlateDecode"), Some(vec![Filter::FlateDecode]));
    assert_eq!(
        one("/Filter [ /A85 /LZW ]"),
        Some(vec![Filter::Ascii85Decode, Filter::LzwDecode])
    );
    assert_eq!(one("/FilterX/FlateDecode"), Some(vec![]));
    assert_eq!(one("/Filter 9 0 R"), None);
    assert_eq!(one("/Filter/Fl#61teDecode"), None);
}

#[test]
fn a_picture_that_swells_is_emptied_and_the_rest_is_left() {
    let data = super::super::fixtures::deflated(&vec![0; MAX_STREAM_BYTES + 1]);
    let mut file = b"5 0 obj <</Subtype/Image/Filter/FlateDecode>>stream\n".to_vec();
    let start = file.len();
    file.extend_from_slice(&data);
    file.extend_from_slice(b"\nendstream");
    assert_eq!(check(&mut file), Ok(false));
    assert!(
        file[start..start + data.len()]
            .iter()
            .all(|byte| *byte == 0)
    );
    assert!(file.ends_with(b"endstream"));
}
