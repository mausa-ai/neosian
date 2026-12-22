-- Return no fields: one row for version 1, none for anything else.
SELECT FROM (SELECT array_agg(version) AS versions FROM {{schema}}.neosian_record_search) m
WHERE m.versions = ARRAY[1]
