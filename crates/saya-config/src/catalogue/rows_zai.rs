use super::ModelInfo;

const READ: &str = "2026-12-05";

// Z.ai model pages (docs.z.ai/guides/llm, /guides/vlm) state a context length
// per model. OpenRouter's `context_length` agrees for every entry except the
// 5.3 pair, where it reports 1,310,720 — the vendor's own page is the primary
// source and says 1M, so that is what is recorded here. Prices: Z.ai pricing
// page (docs.z.ai/guides/overview/pricing), read 2026-12-05, per 1M tokens.
// Image input (`accepts_images`): the "Input Modalities" card of each model
// page (docs.z.ai/guides/llm/glm-5, /glm-4.7, /glm-4.6, /glm-4.5), read
// 2026-12-07, lists "Text" only. The 5.1, 5.2 and 5.3 pages were not read, so
// those rows stay unknown.
pub(super) const ROWS: &[ModelInfo] = &[
    ModelInfo::window("glm-5.3", 1_048_576).priced(1_400_000, Some(260_000), 4_400_000, READ),
    ModelInfo::window("glm-5.3-flash", 1_048_576).priced(150_000, Some(30_000), 500_000, READ),
    ModelInfo::window("glm-5.2", 1_048_576).priced(1_400_000, Some(260_000), 4_400_000, READ),
    ModelInfo::window("glm-5.1", 204_800).priced(1_400_000, Some(260_000), 4_400_000, READ),
    ModelInfo::window("glm-5", 204_800)
        .priced(1_000_000, Some(200_000), 3_200_000, READ)
        .images(false),
    ModelInfo::window("glm-4.7", 204_800)
        .priced(600_000, Some(110_000), 2_200_000, READ)
        .images(false),
    ModelInfo::window("glm-4.6", 204_800)
        .priced(600_000, Some(110_000), 2_200_000, READ)
        .images(false),
    ModelInfo::window("glm-4.5", 131_072)
        .priced(600_000, Some(110_000), 2_200_000, READ)
        .images(false),
];
