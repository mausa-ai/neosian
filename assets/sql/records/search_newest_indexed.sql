-- The first page carries keys only. A common term can fill the result by
-- opening at most 100 records. A selective term falls back to trigram lookup.
WITH first_page AS MATERIALIZED (
    {{head}}
), first_hits AS MATERIALIZED (
    SELECT k.conversation_id, k.turn, k.seq, k.created, k.valid
    FROM first_page k
    CROSS JOIN LATERAL (
        SELECT 1 FROM {{schema}}.turn_records r
        WHERE (r.conversation_id, r.owner, r.part, r.seq) =
              (k.conversation_id, k.owner, k.part, k.seq)
          AND ({{membership}})
        OFFSET 0
    ) matches
), ready AS MATERIALIZED (
    SELECT count(*) >= $5::bigint AS enough FROM first_hits
), matching AS MATERIALIZED (
    -- Conversation IDs are non-null, and appending the empty string keeps the
    -- same comparison. It hides the scope's B-tree access path from the
    -- planner: an unfamiliar ID may otherwise look cheap and scan its whole
    -- turn. Keep the scope as a filter before materializing any matching keys.
    SELECT conversation_id, owner, part, seq, kind FROM {{schema}}.turn_records r
    WHERE NOT (SELECT enough FROM ready)
      AND (r.conversation_id || '') = ANY($1::text[])
      AND r.kind = ANY($2::text[])
      AND ({{membership}})
)
SELECT * FROM (
    SELECT conversation_id, turn, seq, created, valid FROM first_hits
    WHERE (SELECT enough FROM ready)
    UNION ALL
    SELECT * FROM ({{tail}}) indexed_hits
) hits
ORDER BY created DESC, conversation_id COLLATE "C" DESC, turn DESC, seq ASC
LIMIT $5::bigint
