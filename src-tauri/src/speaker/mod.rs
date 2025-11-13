mod embedding;
mod embedding_manager;
mod models;
mod ort_session;
mod segment;
mod segmentation_manager;

pub use embedding::EmbeddingExtractor;
pub use embedding_manager::EmbeddingManager;
pub use models::{PyannoteModel, get_or_download_model};
pub use segment::{SpeechSegment, get_segments, get_speaker_from_embedding, SileroSegmentIterator, get_segments_silero};
pub use segmentation_manager::SegmentationManager;