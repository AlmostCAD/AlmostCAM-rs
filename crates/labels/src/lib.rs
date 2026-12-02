//! Piece labels and shop reports: the label records, the label printer's language and
//! the Code 39 barcode the labels print.

pub mod code39;
pub mod coil_line;
pub mod first_run;
pub mod designer;
pub mod diagnostics;
pub mod job_geometry;
pub mod job_import;
pub mod job_out;
pub mod label_pdf;
pub mod local_time;
pub mod page;
pub mod standards_save;
pub mod stores;
pub mod table_import;
pub mod xlsx;
pub mod pdf;
pub mod png;
pub mod qr;
mod qr_tables;
pub mod records;
pub mod report_pack;
pub mod report_pdf;
pub mod reports;
pub mod zpl;
