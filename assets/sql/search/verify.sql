-- Which of the named records hold every one of the words, whichever piece
-- holds each. A piece is decompressed once, not once per word.
SELECT k.n FROM unnest($1::text[], $2::integer[], $3::integer[])
    WITH ORDINALITY AS k(conversation_id, turn, seq, n)
CROSS JOIN LATERAL (
    SELECT count(DISTINCT w.term) AS held
    FROM (
        SELECT s.folded || '' AS folded FROM {{schema}}.record_search s
        WHERE (s.conversation_id, s.turn, s.seq) = (k.conversation_id, k.turn, k.seq)
        OFFSET 0
    ) AS s
    JOIN unnest($4::text[]) AS w(term) ON strpos(s.folded, w.term COLLATE "C") > 0
) AS h
WHERE h.held = cardinality($4::text[])
