use super::ModelInfo;

const READ: &str = "2026-12-05";

// OpenAI platform model pages (platform.openai.com/docs/models/<id>) for the
// windows. Prices: the Standard text-token table of OpenAI's pricing page
// (developers.openai.com/api/docs/pricing), read 2026-12-05, per 1M tokens.
// Image input (`accepts_images`): the "Input modalities" line of each model
// page (developers.openai.com/api/docs/models/<id>), read 2026-12-07 — "text,
// image" for gpt-4o, gpt-4o-mini, gpt-4.1, gpt-4.1-mini, gpt-5, gpt-5-mini, o3
// and o4-mini; "text" alone for o3-mini. gpt-4.1-nano and gpt-5-nano were not
// read, so they stay unknown.
// The page states no price for gpt-4.1-nano, o3-mini or o4-mini, so those stay
// unpriced.
// Reasoning effort (`reasoning_effort`): the OpenAI reasoning models (the gpt-5
// family and the o-series rows below) take the request parameter; the gpt-4
// rows are not marked, so their effort stays unknown.
pub(super) const ROWS: &[ModelInfo] = &[
    ModelInfo::window("gpt-4o", 128_000)
        .priced(2_500_000, Some(1_250_000), 10_000_000, READ)
        .images(true),
    ModelInfo::window("gpt-4o-mini", 128_000)
        .priced(150_000, Some(75_000), 600_000, READ)
        .images(true),
    ModelInfo::window("gpt-4.1", 1_047_576)
        .priced(2_000_000, Some(500_000), 8_000_000, READ)
        .images(true),
    ModelInfo::window("gpt-4.1-mini", 1_047_576)
        .priced(400_000, Some(100_000), 1_600_000, READ)
        .images(true),
    ModelInfo::window("gpt-4.1-nano", 1_047_576),
    ModelInfo::window("gpt-5", 400_000)
        .priced(1_250_000, Some(125_000), 10_000_000, READ)
        .images(true)
        .effort(true),
    ModelInfo::window("gpt-5-mini", 400_000)
        .priced(250_000, Some(25_000), 2_000_000, READ)
        .images(true)
        .effort(true),
    ModelInfo::window("gpt-5-nano", 400_000)
        .priced(50_000, Some(5_000), 400_000, READ)
        .effort(true),
    ModelInfo::window("o3", 200_000)
        .priced(2_000_000, Some(500_000), 8_000_000, READ)
        .images(true)
        .effort(true),
    ModelInfo::window("o3-mini", 200_000)
        .images(false)
        .effort(true),
    ModelInfo::window("o4-mini", 200_000)
        .images(true)
        .effort(true),
];
