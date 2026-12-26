//! The smallest embedded font there is: one square, drawn for code 33, and no
//! table that says which letter it is.

fn words(values: &[i32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| (*value as i16 as u16).to_be_bytes())
        .collect()
}

/// A font program. With `names`, it lists a table of glyph names as well.
pub(crate) fn program(names: bool) -> Vec<u8> {
    let mut codes = vec![0u8; 256];
    codes[33] = 1;
    let mut cmap = words(&[0, 1, 1, 0, 0, 12, 0, 262, 0]);
    cmap.extend(&codes);
    // One contour of four points on the line.
    let mut square = words(&[1, 0, 0, 500, 500, 3, 0]);
    square.extend([1u8; 4]);
    square.extend(words(&[0, 500, 0, -500]));
    square.extend(words(&[0, 0, 500, 0]));
    let mut head = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0x5f, 0x0f, 0x3c, 0xf5];
    head.extend(words(&[0, 1000]));
    head.extend([0u8; 16]);
    head.extend(words(&[0, 0, 500, 500, 0, 8, 2, 1, 0]));
    let mut across = vec![0, 1, 0, 0];
    across.extend(words(&[
        800, -200, 0, 600, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2,
    ]));
    let mut most = vec![0, 1, 0, 0];
    most.extend(words(&[2, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]));
    let mut offsets = vec![0u8; 8];
    offsets.extend((square.len() as u32).to_be_bytes());
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cmap", cmap),
        (b"glyf", square),
        (b"head", head),
        (b"hhea", across),
        (b"hmtx", words(&[600, 0, 600, 0])),
        (b"loca", offsets),
        (b"maxp", most),
    ];
    if names {
        let mut post = vec![0, 3, 0, 0];
        post.extend([0u8; 28]);
        tables.push((b"post", post));
    }
    let mut out = vec![0, 1, 0, 0];
    out.extend(words(&[tables.len() as i32, 0, 0, 0]));
    let mut at = 12 + 16 * tables.len();
    let mut data = Vec::new();
    for (name, mut table) in tables {
        out.extend(*name);
        out.extend([0u8; 4]);
        out.extend((at as u32).to_be_bytes());
        out.extend((table.len() as u32).to_be_bytes());
        table.resize(table.len().next_multiple_of(4), 0);
        at += table.len();
        data.extend(table);
    }
    out.extend(data);
    out
}
