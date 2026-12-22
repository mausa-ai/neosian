SELECT seq, kind, name, text FROM {{schema}}.turn_records
WHERE (conversation_id, owner, part) = ($1, $2, $3) AND seq >= $4 AND seq < $5
ORDER BY seq
