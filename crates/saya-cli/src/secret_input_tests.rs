use std::io::Cursor;

use super::{SECRET_MAX_BYTES, SecretInputError, read_secret};

fn read(text: &str) -> Result<String, SecretInputError> {
    read_secret(&mut Cursor::new(text.as_bytes().to_vec()), false)
}

#[test]
fn a_piped_line_is_trimmed_of_its_line_ending() {
    assert_eq!(read("sk-test-value\r\n").unwrap(), "sk-test-value");
    assert_eq!(read("sk-test-value").unwrap(), "sk-test-value");
}

#[test]
fn only_the_first_line_is_read() {
    assert_eq!(read("first\nsecond\n").unwrap(), "first");
}

#[test]
fn blank_and_missing_input_are_refused() {
    assert_eq!(read("\n"), Err(SecretInputError::Empty));
    assert_eq!(read("   \n"), Err(SecretInputError::Empty));
    assert_eq!(read(""), Err(SecretInputError::Cancelled));
}

#[test]
fn an_oversized_line_is_refused_without_reading_it_all() {
    let long = "k".repeat(SECRET_MAX_BYTES + 10);
    assert_eq!(read(&long), Err(SecretInputError::TooLong));
    let at_the_bound = "k".repeat(SECRET_MAX_BYTES);
    assert_eq!(read(&at_the_bound).unwrap().len(), SECRET_MAX_BYTES);
}
