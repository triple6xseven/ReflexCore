//! An exact-name key range can be much smaller than the directory catalogue.
//! Never scan all directory paths to test one candidate; broad searches share
//! each path comparison across its rows instead.
use memchr::memmem::Finder;
use std::io;

pub(crate) enum ParentFilter<'query> {
    PerRow(Finder<'query>),
    Indexed(Vec<bool>),
    NoMatches,
}

impl<'query> ParentFilter<'query> {
    pub(crate) fn build<'key>(
        pattern: &'query str,
        candidates: usize,
        directories: usize,
        mut key: impl FnMut(usize) -> &'key str,
        mut check: impl FnMut() -> io::Result<()>,
    ) -> io::Result<Self> {
        let finder = Finder::new(pattern);
        if candidates < directories {
            return Ok(Self::PerRow(finder));
        }
        let mut flags = Vec::with_capacity(directories);
        let mut any = false;
        for i in 0..directories {
            if i % 1024 == 0 {
                check()?;
            }
            let hit = finder.find(key(i).as_bytes()).is_some();
            any |= hit;
            flags.push(hit);
        }
        Ok(if any {
            Self::Indexed(flags)
        } else {
            Self::NoMatches
        })
    }

    pub(crate) fn accepts<'key>(
        &self,
        parent: usize,
        key: impl FnOnce(usize) -> &'key str,
    ) -> bool {
        match self {
            Self::PerRow(pattern) => pattern.find(key(parent).as_bytes()).is_some(),
            Self::Indexed(flags) => flags[parent],
            Self::NoMatches => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn exact_range_reads_only_candidate_parents_instead_of_entire_catalogue() -> io::Result<()> {
        let reads = Cell::new(0);
        let key = |id| {
            reads.set(reads.get() + 1);
            if id == 17 {
                r"C:\CAFÉ\A"
            } else {
                r"C:\ROOT\B"
            }
        };
        let narrow = ParentFilter::build("CAFÉ", 2, 65_536, key, || Ok(()))?;
        assert_eq!(reads.get(), 0);
        assert!(narrow.accepts(17, key));
        assert!(!narrow.accepts(22, key));
        assert_eq!(reads.get(), 2);

        let miss = ParentFilter::build(
            "NEVER",
            0,
            65_536,
            |_| panic!("empty exact range did work"),
            || Ok(()),
        )?;
        assert!(matches!(miss, ParentFilter::PerRow(_)));
        Ok(())
    }

    #[test]
    fn broad_search_reads_each_directory_once_and_checks_deadline_within_the_pass() -> io::Result<()>
    {
        let reads = Cell::new(0);
        let key = |id: usize| {
            reads.set(reads.get() + 1);
            if id % 2 == 0 {
                "FOLDER_A"
            } else {
                "FOLDER_B"
            }
        };
        let broad = ParentFilter::build("A", 65_536, 3_000, key, || Ok(()))?;
        for i in 0..65_536 {
            assert_eq!(broad.accepts(i % 3_000, |_| panic!("re-read")), i % 2 == 0);
        }
        assert_eq!(reads.get(), 3_000);
        assert!(matches!(
            ParentFilter::build("C", 65_536, 3_000, key, || Ok(()))?,
            ParentFilter::NoMatches
        ));
        reads.set(0);
        let result = ParentFilter::build("A", 65_536, 3_000, key, || {
            if reads.get() >= 1_024 {
                Err(io::ErrorKind::TimedOut.into())
            } else {
                Ok(())
            }
        });
        assert!(matches!(result, Err(e) if e.kind() == io::ErrorKind::TimedOut));
        assert_eq!(reads.get(), 1_024);
        Ok(())
    }
}
