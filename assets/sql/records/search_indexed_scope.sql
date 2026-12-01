-- A small scope keeps its direct lookup, even on an indexed store. Use mapped
-- turn sizes so a routing decision never reads record bodies or open drafts.
SELECT COALESCE((
    SELECT SUM(m.bytes) FROM {{schema}}.record_turns m
    WHERE m.conversation_id = ANY($1::text[])
      AND ($2::text IS NULL OR m.created_at >= $2::text::timestamptz)
      AND ($3::text IS NULL OR m.created_at < $3::text::timestamptz)
), 0) >= $4::bigint
AND (
    SELECT COUNT(DISTINCT a.attname) = 2
    FROM pg_index i
    JOIN pg_class idx ON idx.oid = i.indexrelid
    JOIN pg_am am ON am.oid = idx.relam
    JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = i.indkey[0]
    JOIN pg_opclass op ON op.oid = i.indclass[0]
    WHERE i.indrelid = '{{schema}}.turn_records'::regclass
      AND am.amname = 'gin' AND op.opcname = 'gin_trgm_ops'
      AND a.attname IN ('text', 'name') AND a.attcollation = i.indcollation[0]
      AND i.indnkeyatts = 1 AND i.indpred IS NULL AND i.indexprs IS NULL
      AND i.indisvalid AND i.indisready AND i.indislive
) AS use_indexed
