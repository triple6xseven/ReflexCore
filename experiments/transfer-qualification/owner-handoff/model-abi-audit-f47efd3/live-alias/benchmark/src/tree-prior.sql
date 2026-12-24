SELECT file_id FROM entry WHERE scope=? AND file_id IS NOT NULL AND NOT is_directory
         AND file_id IN (
             SELECT e.file_id FROM entry e JOIN directory d ON d.id=e.parent AND d.scope=e.scope
             WHERE e.scope=? AND e.file_id IS NOT NULL AND NOT e.is_directory
               AND (d.relative=? OR (d.relative>=? AND d.relative<?))
         ) GROUP BY file_id HAVING count(*)>1 LIMIT ?