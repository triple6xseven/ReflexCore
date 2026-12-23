use super::{Result, decode_preview, framed_session, search_preview_request, store};

pub(super) fn run() -> Result<()> {
    framed_session::run(
        framed_session::Oversize::Recover,
        |input, cancel, deadline, publish| {
            let query = decode_preview(input)?;
            let mut reader = store::Index::required()?;
            search_preview_request(&mut reader.db, query, cancel, deadline, &mut |page| {
                publish(&page)
            })
        },
    )
}
