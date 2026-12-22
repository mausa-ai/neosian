INSERT INTO {{schema}}.record_search (conversation_id, turn, seq, piece, kind, length, folded)
SELECT $1, $2, p.seq, p.piece, p.kind, p.length, p.folded
FROM unnest($3::integer[], $4::integer[], $5::text[], $6::bigint[], $7::text[])
    AS p(seq, piece, kind, length, folded)
ON CONFLICT (conversation_id, turn, seq, piece) DO NOTHING
