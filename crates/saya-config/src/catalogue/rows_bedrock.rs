use super::ModelInfo;

// Amazon Bedrock model ids. The default is a row so a fresh setup resolves.
// Window and image input: the Amazon Nova model card in the Bedrock user guide
// (VERIFY against the current guide). Prices stay unknown: Bedrock prices vary
// by region and tier, and a user states them in `[ai]`.
pub(super) const ROWS: &[ModelInfo] =
    &[ModelInfo::window("amazon.nova-lite-v1:0", 300_000).images(true)];
