UPDATE {{schema}}.record_search_turns SET next_seq = $3, done = $4
WHERE (conversation_id, turn) = ($1, $2)
