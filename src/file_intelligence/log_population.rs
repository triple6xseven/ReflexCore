//! Evidence required before ranking today's indexed logs. Enumeration can
//! complete without a last-write time. SQL NULL is not evidence of another day.
use rusqlite::{params, Connection};
use std::ops::Range;

const LOG: &str = "e.scope=?1 AND e.is_directory=0 AND e.extension='LOG'";
const DAY: &str = "e.modified>=?2 AND e.modified<?3";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Population {
    UnknownDay,
    Empty,
    UnknownSize(u32),
    Sized { total: u32, maximum: i64 },
}

pub(super) fn population(
    db: &Connection,
    scope: i64,
    day: &Range<i64>,
) -> rusqlite::Result<Population> {
    let (possible, dated, sized, maximum): (u32, u32, u32, Option<i64>) = db.query_row(
        &format!(
            "SELECT count(*),count(e.modified),count(CASE WHEN e.size>=0 THEN 1 END),max(e.size)
             FROM entry e WHERE {LOG} AND (e.modified IS NULL OR ({DAY}))"
        ),
        params![scope, day.start, day.end],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(if possible != dated {
        Population::UnknownDay
    } else if possible == 0 {
        Population::Empty
    } else if sized != possible {
        Population::UnknownSize(possible)
    } else {
        Population::Sized {
            total: possible,
            maximum: maximum.ok_or(rusqlite::Error::QueryReturnedNoRows)?,
        }
    })
}

pub(super) fn known_day() -> String {
    format!("{LOG} AND {DAY}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_date_never_proves_absence_or_a_maximum() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE entry(scope,is_directory,extension,modified,size);
            INSERT INTO entry VALUES(1,0,'LOG',9,NULL),(1,0,'LOG',20,NULL),
                (2,0,'LOG',NULL,999),(1,1,'LOG',NULL,999),(1,0,'TXT',NULL,999);",
        )?;
        let read = || population(&db, 1, &(10..20));
        assert_eq!(read()?, Population::Empty);
        db.execute("INSERT INTO entry VALUES(1,0,'LOG',NULL,999)", [])?;
        assert_eq!(read()?, Population::UnknownDay);
        db.execute_batch("INSERT INTO entry VALUES(1,0,'LOG',10,17),(1,0,'LOG',19,16);")?;
        assert_eq!(read()?, Population::UnknownDay);
        db.execute("DELETE FROM entry WHERE scope=1 AND is_directory=0 AND extension='LOG' AND modified IS NULL", [])?;
        assert_eq!(
            read()?,
            Population::Sized {
                total: 2,
                maximum: 17
            }
        );
        db.execute("INSERT INTO entry VALUES(1,0,'LOG',15,NULL)", [])?;
        assert_eq!(read()?, Population::UnknownSize(3));
        db.execute("UPDATE entry SET size=-1 WHERE modified=15", [])?;
        assert_eq!(read()?, Population::UnknownSize(3));
        Ok(())
    }
}
