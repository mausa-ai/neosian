-- The records of indexed turns that hold any of the words, and how often
-- each. A fingerprint names the blocks worth reading; the text decides. A
-- piece is decompressed once, not once per word.
SELECT b.conversation_id, b.turn, s.seq, w.i, min(s.length) AS length,
       sum(w.count)::bigint AS count,
       (extract(epoch FROM t.created_at) * 1000000)::bigint AS created,
       (m.created_at = t.created_at AND t.turn > 0 AND m.bytes >= 0
        AND t.messages = '[]'::jsonb AND s.seq >= 0 AND s.seq < m.records) AS valid
FROM unnest($1::text[], $2::integer[]) AS c(id, first)
CROSS JOIN LATERAL (
    SELECT b.conversation_id, b.turn, b.seq, b.piece, b.last_seq, b.last_piece
    FROM {{schema}}.record_search_blocks b
    WHERE b.conversation_id = c.id AND b.turn >= c.first AND ({{held}})
    OFFSET 0
) AS b
JOIN {{schema}}.record_search_turns q ON (q.conversation_id, q.turn) = (b.conversation_id, b.turn)
JOIN {{schema}}.record_turns m ON (m.conversation_id, m.turn) = (b.conversation_id, b.turn)
JOIN {{schema}}.turns t ON (t.conversation_id, t.turn) = (b.conversation_id, b.turn)
CROSS JOIN LATERAL (
    SELECT s.seq, s.length, s.folded || '' AS folded FROM {{schema}}.record_search s
    WHERE (s.conversation_id, s.turn) = (t.conversation_id, t.turn)
      AND (s.seq, s.piece) >= (b.seq, b.piece) AND (s.seq, s.piece) <= (b.last_seq, b.last_piece)
      AND s.kind = ANY($4::text[])
    OFFSET 0
) AS s
CROSS JOIN LATERAL (
    SELECT w.i, (octet_length(s.folded) - octet_length(replace(s.folded, w.term COLLATE "C", '')))
                / octet_length(w.term) AS count
    FROM unnest($3::text[]) WITH ORDINALITY AS w(term, i)
    WHERE strpos(s.folded, w.term COLLATE "C") > 0
    OFFSET 0
) AS w
WHERE q.done AND t.neosian_format = 2 AND NOT t.redacted
  AND ($5::text IS NULL OR t.created_at >= $5::text::timestamptz)
  AND ($6::text IS NULL OR t.created_at < $6::text::timestamptz)
GROUP BY b.conversation_id, b.turn, s.seq, w.i, t.created_at, t.turn, t.messages,
         m.created_at, m.bytes, m.records
LIMIT $7::bigint
