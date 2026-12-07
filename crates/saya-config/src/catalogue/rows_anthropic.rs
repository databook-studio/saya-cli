use super::ModelInfo;

const READ: &str = "2026-12-05";

// Anthropic model pages (platform.claude.com/docs/en/models/<id>/overview):
// 1M across the current lineup, 200K for the 4.5 generation and Haiku 4.5.
// Prices: Anthropic's pricing page (platform.claude.com/docs/en/about-claude/pricing),
// read 2026-12-05, base input, cache hits and output per 1M tokens.
// Image input (`accepts_images`): the supported-models list of the vision page
// (platform.claude.com/docs/en/build-with-claude/vision), read 2026-12-07. It
// names claude-opus-5, claude-sonnet-5, claude-haiku-4-5-20251001 and
// claude-opus-4-5-20251101 (the dated ids of the two aliases recorded here);
// claude-sonnet-4-5 is not on that list, so it stays unknown.
pub(super) const ROWS: &[ModelInfo] = &[
    ModelInfo::window("claude-opus-5", 1_000_000)
        .priced(5_000_000, Some(500_000), 25_000_000, READ)
        .images(true),
    ModelInfo::window("claude-sonnet-5", 1_000_000)
        .priced(2_000_000, Some(200_000), 10_000_000, READ)
        .images(true),
    ModelInfo::window("claude-haiku-4-5", 200_000)
        .priced(1_000_000, Some(100_000), 5_000_000, READ)
        .images(true),
    ModelInfo::window("claude-opus-4-5", 200_000)
        .priced(5_000_000, Some(500_000), 25_000_000, READ)
        .images(true),
    ModelInfo::window("claude-sonnet-4-5", 200_000).priced(
        3_000_000,
        Some(300_000),
        15_000_000,
        READ,
    ),
];
