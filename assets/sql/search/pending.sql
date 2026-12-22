SELECT seq, kind, name, text FROM {{schema}}.turn_records
WHERE (conversation_id, owner, part) = ($1, $2, $3) AND kind = ANY($4::text[])
ORDER BY seq
