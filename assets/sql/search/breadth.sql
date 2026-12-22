-- How many blocks can hold each word, in one pass over the fingerprints of
-- the conversations in scope and of no other. No text is read.
SELECT ARRAY[{{counts}}]::bigint[] AS blocks
FROM unnest($1::text[], $2::integer[]) AS c(id, first)
CROSS JOIN LATERAL (
    SELECT b.grams FROM {{schema}}.record_search_blocks b
    WHERE b.conversation_id = c.id AND b.turn >= c.first
    OFFSET 0
) AS b
