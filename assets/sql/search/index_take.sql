-- The newest turns waiting, each held by one indexer. A turn being erased
-- is locked by its erasure and skipped; one held here is erased, with what
-- was indexed, as soon as this transaction ends.
SELECT q.conversation_id, q.turn, q.next_seq, m.owner, m.part, m.records
FROM {{schema}}.record_search_turns q
JOIN {{schema}}.record_turns m ON (m.conversation_id, m.turn) = (q.conversation_id, q.turn)
WHERE NOT q.done
ORDER BY q.created_at DESC
LIMIT 32
FOR UPDATE OF q SKIP LOCKED
