"""Portable differential test: compile the unmodified production traversal body."""
import pathlib
import sys
src=pathlib.Path(sys.argv[1]).read_text()
start=src.index("    let mut pending = vec![Pending {",src.index("pub fn run_worker"))
end=src.index("    let mut report = json!({",start)
here=pathlib.Path(__file__).resolve().parent
print((here/"walker.rs.txt").read_text()+src[start:end]+(here/"tests.rs.txt").read_text())
