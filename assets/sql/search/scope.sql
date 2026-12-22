-- The stored size of the visible turns in scope, from their mappings alone.
SELECT coalesce(sum(m.bytes), 0)::bigint AS bytes
FROM {{schema}}.record_turns m
WHERE m.conversation_id = ANY($1::text[])
  AND ($2::text IS NULL OR m.created_at >= $2::text::timestamptz)
  AND ($3::text IS NULL OR m.created_at < $3::text::timestamptz)
