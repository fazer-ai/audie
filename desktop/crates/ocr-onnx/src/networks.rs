use std::path::Path;

use ort::environment::Environment;
use ort::ep::CPU;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::TensorRef;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum OcrError {
    #[error("a file of the model is missing")]
    ModelMissing,
    #[error("the picture could not be read: {detail}")]
    Failed { detail: String },
    #[error("it was cancelled")]
    Cancelled,
}

impl From<ort::Error> for OcrError {
    fn from(error: ort::Error) -> Self {
        Self::Failed {
            detail: error.to_string(),
        }
    }
}

/// A network from a picture to a table of numbers.
pub(crate) struct Network(Session);

/// Rows of numbers, all of the same length.
pub(crate) struct Table {
    pub(crate) values: Vec<f32>,
    pub(crate) columns: usize,
}

impl Network {
    pub(crate) fn load(
        runtime: &Environment,
        file: &Path,
        threads: usize,
    ) -> Result<Self, OcrError> {
        if !file.is_file() {
            return Err(OcrError::ModelMissing);
        }
        let session = Session::builder(runtime).and_then(|builder| {
            builder
                .with_optimization_level(GraphOptimizationLevel::Level3)?
                // Every line has its own width, and the arena keeps the memory of all.
                .with_execution_providers([CPU::default().with_arena_allocator(false).build()])?
                .with_parallel_execution(false)?
                .with_intra_threads(threads)?
                .commit_from_file(file)
        })?;
        Ok(Self(session))
    }

    /// `planes` has three of `width` by `height`.
    pub(crate) fn run(
        &mut self,
        planes: &[f32],
        width: usize,
        height: usize,
    ) -> Result<Table, OcrError> {
        let picture = TensorRef::from_array_view(([1, 3, height, width], planes))?;
        let outputs = self.0.run(ort::inputs![picture])?;
        let Some((_, table)) = outputs.iter().next() else {
            return Err(OcrError::Failed {
                detail: "the model gives nothing".into(),
            });
        };
        let (shape, values) = table.try_extract_tensor::<f32>()?;
        let columns = shape.last().and_then(|&size| usize::try_from(size).ok());
        Ok(Table {
            values: values.to_vec(),
            columns: columns.unwrap_or_default().max(1),
        })
    }
}
