use crate::ConfigFile;

/// The user's own price, as the trusted layers state it in `[ai]`: input,
/// output and cached input.
pub(super) struct ProtectedPrices([Option<f64>; 3]);

pub(super) fn snapshot(file: &ConfigFile) -> ProtectedPrices {
    ProtectedPrices([
        file.ai.price_input_per_mtok,
        file.ai.price_output_per_mtok,
        file.ai.price_cached_input_per_mtok,
    ])
}

/// Restores the trusted prices and returns the dotted names a project tried to
/// override.
pub(super) fn revert(file: &mut ConfigFile, trusted: &ProtectedPrices) -> Vec<String> {
    let mut ignored = Vec::new();
    let ai = &mut file.ai;
    let stated = [
        ("input", &mut ai.price_input_per_mtok),
        ("output", &mut ai.price_output_per_mtok),
        ("cached_input", &mut ai.price_cached_input_per_mtok),
    ];
    for ((name, value), trusted) in stated.into_iter().zip(trusted.0) {
        if *value != trusted {
            *value = trusted;
            ignored.push(format!("ai.price_{name}_per_mtok"));
        }
    }
    ignored
}
