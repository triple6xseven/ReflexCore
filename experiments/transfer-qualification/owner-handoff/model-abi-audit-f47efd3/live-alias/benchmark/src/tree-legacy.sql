SELECT e.file_id FROM entry e NOT INDEXED WHERE e.scope=? AND e.file_id IS NOT NULL AND NOT e.is_directory
         AND e.file_id IN (
             SELECT child.file_id FROM entry child JOIN directory d ON d.id=child.parent AND d.scope=child.scope
             WHERE child.scope=? AND child.file_id IS NOT NULL AND NOT child.is_directory
               AND (d.relative=? OR (d.relative>=? AND d.relative<?))
         ) GROUP BY e.file_id HAVING count(*)>1 LIMIT ?