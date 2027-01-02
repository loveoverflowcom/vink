-- Disposable browser fixtures only. The PostgreSQL tests exercise operator authority.
-- Deliberately inject < and > into the summary below the importer validation
-- boundary to verify escaping even for malformed metadata.
BEGIN;
INSERT INTO sketch_tags(id,slug,label,label_key,search_key)
VALUES ('00000000-1519-4000-8000-000000000003','thẻ-thử','Thẻ thử','thẻ thử','the thu');
INSERT INTO sketches(id) VALUES
 ('00000000-1519-4000-8000-000000000001'), ('00000000-1519-4000-8000-000000000002');
INSERT INTO sketch_revisions(sketch_id,revision,title,description,lang,slug,opening,frame_count,tag_count,document,digest)
SELECT id, 1, title, description, 'vi', slug, 'Dòng thử', 2, 1,
  $json$
  {
    "schema_version":1,
    "frames":[
      {"id":"a","blocks":[{"voice":"work","verse":true,"text":"Dòng thử\n  Dòng thứ hai\n\nKhổ thơ cuối","source":"s"}]},
      {"id":"b","blocks":[{"voice":"editor","verse":false,"text":"Đoạn thử của người biên tập.","source":null}]}
    ],
    "sources":[{"id":"s","credit":"Nguồn tổng hợp","url":null}],
    "ai_assistance":"Hỗ trợ kiểm tra chính tả.",
    "ending":{"kind":"write_prompt","text":"Viết một dòng mới."}
  }$json$::jsonb, repeat('a',64)
FROM (VALUES
  ('00000000-1519-4000-8000-000000000001'::uuid,'Mẫu "A" < B & C','Mô tả một <hai> & ba','net-thu'),
  ('00000000-1519-4000-8000-000000000002'::uuid,'Bài thử thứ hai','Mô tả hai','thu-hai')
) AS samples(id,title,description,slug);
INSERT INTO sketch_revision_tags
SELECT id,1,1,'00000000-1519-4000-8000-000000000003' FROM sketches WHERE id::text LIKE '00000000-1519-%';
INSERT INTO sketch_publications
SELECT id,1,now(),now(),NULL FROM sketches WHERE id::text LIKE '00000000-1519-%';
COMMIT;
