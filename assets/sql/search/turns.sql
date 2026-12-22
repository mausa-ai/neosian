-- The visible turns in scope, newest first: the indexed ones, or those that
-- still wait. Keys and sizes only.
SELECT q.conversation_id, q.turn, m.owner, m.part, m.bytes,
       (extract(epoch FROM t.created_at) * 1000000)::bigint AS created,
       (m.created_at = t.created_at AND t.turn > 0 AND m.bytes >= 0
        AND t.messages = '[]'::jsonb) AS valid
FROM {{schema}}.record_search_turns q
JOIN {{schema}}.record_turns m ON (m.conversation_id, m.turn) = (q.conversation_id, q.turn)
JOIN {{schema}}.turns t ON (t.conversation_id, t.turn) = (q.conversation_id, q.turn)
WHERE q.done = $4 AND t.neosian_format = 2 AND NOT t.redacted
  AND q.conversation_id = ANY($1::text[])
  AND ($2::text IS NULL OR t.created_at >= $2::text::timestamptz)
  AND ($3::text IS NULL OR t.created_at < $3::text::timestamptz)
ORDER BY t.created_at DESC, q.conversation_id COLLATE "C" DESC, q.turn DESC
