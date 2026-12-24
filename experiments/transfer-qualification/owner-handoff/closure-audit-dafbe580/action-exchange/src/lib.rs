mod skill_registry {
    pub(crate) mod saved_text {
        #[derive(serde::Serialize)]
        pub(crate) struct Evidence<'a> { pub label: &'a str }
    }
}
mod task_integrity;
