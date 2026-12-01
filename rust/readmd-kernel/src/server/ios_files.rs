//! Coordinate the complete read/replace transaction with the selected iOS file provider.
use super::{ApiError, ApiResult};
use block2::StackBlock;
use objc2_foundation::{NSFileCoordinator, NSFileCoordinatorReadingOptions, NSFileCoordinatorWritingOptions, NSString, NSURL};
use std::{cell::{Cell, RefCell}, panic::{catch_unwind, resume_unwind, AssertUnwindSafe}, path::Path, ptr::NonNull};

pub(super) fn coordinate<T>(path: &Path, writing: bool, operation: impl FnOnce() -> ApiResult<T>) -> ApiResult<T> {
    let path_text = path.to_str().ok_or_else(|| ApiError::bad_request("invalid_path"))?;
    let requested = NSURL::fileURLWithPath(&NSString::from_str(path_text));
    let coordinator = NSFileCoordinator::new();
    let operation = RefCell::new(Some(operation));
    let result = RefCell::new(None);
    let calls = Cell::new(0usize);
    let accessor = StackBlock::new(|actual: NonNull<NSURL>| {
        // The provider can move a document between selection and coordination.
        // A relocated URL requires a fresh open and identity check.
        let actual = unsafe { actual.as_ref() };
        calls.set(calls.get().saturating_add(1));
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            if actual.path().as_deref() != requested.path().as_deref() {
                return Err(ApiError::new(409, "document_operation_identity_changed"));
            }
            let operation = operation.take().ok_or_else(|| ApiError::new(409, "document_operation_unavailable"))?;
            operation()
        }));
        result.replace(Some(outcome));
    });
    let mut error = None;
    if writing {
        coordinator.coordinateWritingItemAtURL_options_error_byAccessor(&requested, NSFileCoordinatorWritingOptions::empty(), Some(&mut error), &accessor);
    } else {
        coordinator.coordinateReadingItemAtURL_options_error_byAccessor(&requested, NSFileCoordinatorReadingOptions::empty(), Some(&mut error), &accessor);
    }
    // A writer's successful callback is not a successful coordination result.
    // Dropping its value on native rejection leaves PublicationUnknown intact.
    if error.is_some() || calls.get() != 1 {
        return Err(ApiError::new(409, "document_operation_unavailable"));
    }
    match result.into_inner() {
        Some(Ok(value)) => value,
        Some(Err(panic)) => resume_unwind(panic),
        None => Err(ApiError::new(409, "document_operation_unavailable")),
    }
}
