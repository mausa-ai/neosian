-- Every occurrence of the words in the named turns' pieces, by record. A
-- piece is decompressed once, not once per word.
SELECT k.n, s.seq, min(s.length) AS length, w.i,
       sum((octet_length(s.folded) - octet_length(replace(s.folded, w.term COLLATE "C", '')))
           / octet_length(w.term))::bigint AS count
FROM unnest($1::text[], $2::integer[]) WITH ORDINALITY AS k(conversation_id, turn, n)
CROSS JOIN LATERAL (
    SELECT s.seq, s.length, s.folded || '' AS folded FROM {{schema}}.record_search s
    WHERE (s.conversation_id, s.turn) = (k.conversation_id, k.turn) AND s.kind = ANY($3::text[])
    OFFSET 0
) AS s
JOIN unnest($4::text[]) WITH ORDINALITY AS w(term, i)
  ON strpos(s.folded, w.term COLLATE "C") > 0
GROUP BY k.n, s.seq, w.i
ORDER BY k.n, s.seq, w.i
