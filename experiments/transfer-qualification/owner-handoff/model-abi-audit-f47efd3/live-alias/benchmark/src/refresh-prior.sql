SELECT e.id,d.relative,e.name,e.size,e.created,e.modified,e.attributes
                 FROM entry e JOIN directory d ON d.id=e.parent AND d.scope=e.scope
                 WHERE e.scope=? AND e.file_id=? AND e.file_id IS NOT NULL AND NOT e.is_directory
                 LIMIT ?