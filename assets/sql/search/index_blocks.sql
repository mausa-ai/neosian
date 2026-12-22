INSERT INTO {{schema}}.record_search_blocks
    (conversation_id, turn, seq, piece, last_seq, last_piece, grams)
SELECT $1, $2, b.seq, b.piece, b.last_seq, b.last_piece, b.grams
FROM unnest($3::integer[], $4::integer[], $5::integer[], $6::integer[], $7::bytea[])
    AS b(seq, piece, last_seq, last_piece, grams)
ON CONFLICT (conversation_id, turn, seq, piece) DO NOTHING
