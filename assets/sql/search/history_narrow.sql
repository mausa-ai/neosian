-- Turns that can hold a word by their blocks' fingerprints, and every turn
-- not indexed yet. The caller's match decides; where the database folds I to
-- another letter than ours, it decides alone.
(lower('I') <> 'i' OR (m.conversation_id, m.turn) IN (
    SELECT q.conversation_id, q.turn FROM {{schema}}.record_search_turns q
    WHERE NOT q.done AND ($2::text[] IS NULL OR q.conversation_id = ANY($2::text[]))
    UNION ALL
    SELECT b.conversation_id, b.turn FROM {{schema}}.record_search_blocks b
    WHERE ($2::text[] IS NULL OR b.conversation_id = ANY($2::text[])) AND ({{held}})
))
