//! The installed Workbench adapters shared by both dispatch transports.

mod inspection;
mod modeling;
mod variable_table;
mod workbench;

use crate::adapter::WorkbenchAdapter;

pub(crate) static REGISTERED: std::sync::LazyLock<Vec<WorkbenchAdapter>> =
    std::sync::LazyLock::new(|| {
        [
            workbench::ADAPTERS,
            inspection::TOOLS,
            std::slice::from_ref(&variable_table::TOOL),
            modeling::ADAPTERS,
            crate::assembly_adapter::TOOLS,
        ]
        .concat()
    });
