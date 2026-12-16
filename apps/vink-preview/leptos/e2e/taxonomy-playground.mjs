import assert from 'node:assert/strict';
import {execFileSync,spawn} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {once} from 'node:events';
import {enter} from '../../../vink-web/e2e/publication-author-smoke.mjs';

const api='/api/v1/internal/taxonomy';
function sql(statement) {
  const url=new URL(process.env.DATABASE_URL);
  assert.equal(url.pathname,'/vink_taxonomy_scratch_web');
  return execFileSync('psql',['-XAt','-v','ON_ERROR_STOP=1','-c',statement],{encoding:'utf8',
    env:{PATH:process.env.PATH,PGHOST:url.hostname,PGPORT:url.port,PGUSER:decodeURIComponent(url.username),PGPASSWORD:decodeURIComponent(url.password),PGDATABASE:url.pathname.slice(1)}}).trim();
}
function uuid(value){assert.match(value,/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/);return value;}
async function get(page,path) {
  return page.eval(`fetch(${JSON.stringify(path)},{cache:"no-store"}).then(async r=>({status:r.status,body:await r.text(),etag:r.headers.get('etag'),cache:r.headers.get('cache-control')}))`);
}
async function choose(page,selector,value){
  await page.eval(`(()=>{const el=document.querySelector(${JSON.stringify(selector)});el.value=${JSON.stringify(value)};el.dispatchEvent(new Event('change',{bubbles:true}));})()`);
}

export async function taxonomyPlayground(page,args) {
  const {base}=args;
  const url=base+'/taxonomy-playground/';
  await page.goto(base+'/');
  assert.equal((await get(page,api)).status,401);
  const actor=uuid(await enter(page,{args,base,seen:new Set()},'taxonomy-739@vi-du.vn','Người thử phân loại'));
  const work='33333333-3333-4333-8333-333333333333';
  const rev='44444444-4444-4444-8444-444444444444';
  assert.equal((await get(page,api+'/'+rev)).status,403);
  // Independent public corpus supplies page 2. Choose a new, paired synthetic revision of the
  // sample work with a sealed Ký ức metadata snapshot, without changing the original bytes.
  sql(readFileSync('apps/vink-web/e2e/fixtures/discovery-publications.sql','utf8'));
  const revision=uuid(sql('SELECT gen_random_uuid()'));
  const snapshot=uuid(sql('SELECT gen_random_uuid()'));
  const root=uuid(sql("SELECT id FROM tags WHERE label='Ký ức'"));
  const family=uuid(sql("SELECT id FROM tags WHERE label='Gia đình'"));
  const mother=uuid(sql("SELECT id FROM tags WHERE label='Tình mẹ'"));
  function child(parent,label){
    const version=sql('SELECT version FROM tag_catalog');
    execFileSync(process.env.VINK_E2E_APP_BIN,['tag','create-child',version,parent,label],{stdio:'pipe'});
    return uuid(sql("SELECT id FROM tags WHERE label='"+label+"'"));
  }
  const youth=child(root,'Tuổi thơ');
  const kin=child(root,'Tình thân');
  sql(`BEGIN;
    INSERT INTO work_metadata_snapshots(id,work_id,metadata_version,digest) VALUES('${snapshot}','${work}',1,work_metadata_digest(NULL,ARRAY['${root}'::uuid]));
    INSERT INTO work_metadata_snapshot_tags(snapshot_id,slot,tag_id,facet) VALUES('${snapshot}',1,'${root}','theme');
    INSERT INTO revisions(id,work_id,title,document,content_hash,created_by,metadata_snapshot_id) SELECT '${revision}',work_id,title,document,content_hash,created_by,'${snapshot}' FROM revisions WHERE id='${rev}';
    INSERT INTO taxonomy_fixture_grants(work_id,revision_id,principal_id,basis) VALUES('${work}','${revision}','${actor}','synthetic-taxonomy-local-v1');
    UPDATE publications SET revision_id='${revision}',metadata_snapshot_id='${snapshot}',generation=generation+1 WHERE work_id='${work}';
    COMMIT;`);
  assert.equal(sql("SELECT count(*) FROM taxonomy_publication_events"),'1');
  const worker=spawn(process.env.VINK_E2E_WORKER_BIN,[],{env:{PATH:process.env.PATH,DATABASE_URL:process.env.DATABASE_URL,VINK_PROFILE:'local',VINK_TAXONOMY_PLAYGROUND:'enabled'},stdio:['ignore','inherit','inherit']});
  try {
    const endpoint=api+'/'+revision;
    const error=await page.eval(`fetch('${endpoint}',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({scenario:'CANARY_PRIVATE_739'})}).then(async r=>[r.status,await r.text()])`);
    assert.equal(error[0],422);assert.ok(!error[1].includes('CANARY_PRIVATE_739'));
    const assets=await fetch(base+'/taxonomy-playground/captures/');
    assert.ok(assets.status===404 || !(await assets.text()).includes('Index of'));
    const view=async()=>{await page.goto(url);await page.waitFor("document.querySelector('#taxonomy-run')","authorized Preview");};
    const wire=async()=>{const r=await get(page,endpoint);assert.equal(r.status,200);assert.match(r.cache,/no-store/);return JSON.parse(r.body);};
    const statusText = "document.querySelector('.taxonomy-playground > [role=status]')?.textContent.trim()";
    const acknowledgedId = `(${statusText})?.match(/^Đã nhận job "?([0-9a-f-]+)"?$/)?.[1]`;
    async function waitPlayground(expression, label) {
      try {
        await page.waitFor(expression, label);
      } catch (error) {
        const snapshot = await wire().catch(() => null);
        const jobs = snapshot?.jobs.map(({id, generation, provenance, state, reason}) =>
          ({id, generation, provenance, state, reason}));
        throw new Error(`${error.message}. Playground status ${await page.eval(statusText)}. Jobs ${JSON.stringify(jobs)}`, {cause: error});
      }
    }
    async function submit(scenario, ids) {
      const previousId = (await page.eval(acknowledgedId)) ?? null;
      await choose(page, '#taxonomy-scenario', scenario);
      for (const id of ids) await page.click('input[value="' + id + '"]');
      await page.click('#taxonomy-run');
      await waitPlayground(`Boolean(${acknowledgedId}) && ${acknowledgedId} !== ${JSON.stringify(previousId)}`, 'enqueue ' + scenario);
      return uuid(await page.eval(acknowledgedId));
    }
    async function waitJob(id, expected, scenario) {
      await waitPlayground(`Array.from(document.querySelectorAll('#taxonomy-jobs li')).some(row =>
        row.textContent.startsWith(${JSON.stringify(id + ' · ')}) && row.dataset.state === ${JSON.stringify(expected)})`,
        'job ' + scenario + ' ' + expected);
      const job = (await wire()).jobs.find(job => job.id === id);
      assert.equal(job?.state, expected, scenario);
      return job;
    }
    const run = async (scenario, ids = [], expected = 'applied') =>
      waitJob(await submit(scenario, ids), expected, scenario);
    async function overrides(tag,kind){
      const before=(await wire()).override_version;
      await choose(page,'#taxonomy-tag',tag);await choose(page,'#taxonomy-action',kind);
      await page.eval("(()=>{const el=document.querySelector('#taxonomy-reason');el.value='Kiểm chứng fixture';el.dispatchEvent(new Event('input',{bubbles:true}))})()");
      await page.click('#taxonomy-override');
      await page.waitFor(`document.querySelector('#taxonomy-effective')?.dataset.overrideVersion==='${before+1}'`,'committed override '+kind);
      assert.equal((await wire()).override_version,before+1);
      await view();
    }
    const publicState=async()=>{
      const first=await get(page,'/api/v1/works?limit=2');
      assert.equal(first.status,200);
      const cursor=JSON.parse(first.body).next_cursor;assert.ok(cursor);
      return Promise.all([Promise.resolve(first),get(page,'/api/v1/works?limit=2&cursor='+encodeURIComponent(cursor)),
        get(page,'/api/v1/works/'+work+'/reader'),get(page,'/api/v1/works/'+work+'/publication')]);
    };
    const membership=async(slug)=>{
      const r=await get(page,'/api/v1/works?tag='+encodeURIComponent(slug));
      assert.equal(r.status,200);return JSON.parse(r.body).works.some(w=>w.work_id===work);
    };
    const slug=(id)=>sql("SELECT slug FROM tags WHERE id='"+id+"'");
    const reader=async(present,absent)=>{
      await page.goto(base+'/w/'+work+'/mau-mua-tren-pho-cu');
      await page.waitFor(`document.querySelector('.vk-reader')?.dataset.revision==='${revision}'`,'real Reader');
      const text=await page.eval("document.querySelector('.vk-reader').textContent");
      for(const label of present)assert.ok(text.includes(label),label);
      for(const label of absent)assert.ok(!text.includes(label),label);
    };
    await view();
    const baseline=await publicState();
    assert.equal((await get(page,endpoint)).cache,'private, no-store');
    // The publication event can materialize between a read and an explicit submit, so
    // verify its completion separately and follow each manual action's acknowledged ID.
    await waitPlayground(`fetch(${JSON.stringify(endpoint)}, {cache:'no-store'}).then(async response =>
      response.ok && (await response.json()).jobs.some(job => job.generation === 1 &&
        job.provenance === 'MOCK' && job.state === 'applied'))`, 'publication-triggered mock completion');
    await view();
    const [automatic] = (await wire()).jobs;
    assert.equal(automatic.generation, 1);
    assert.equal(automatic.provenance, 'MOCK');
    assert.deepEqual(await publicState(), baseline);
    const manual = await run('manual',[mother,youth]);
    assert.equal(manual.provenance, 'MANUAL');
    await view();assert.deepEqual(new Set((await wire()).shadow),new Set([mother,youth]),'reloaded shadow from manual result');
    await page.waitFor("document.querySelector('#taxonomy-shadow')?.textContent.includes('Tình mẹ') && document.querySelector('#taxonomy-shadow')?.textContent.includes('Tuổi thơ')",'reload renders committed shadow');
    assert.deepEqual(await publicState(),baseline);
    assert.ok(baseline.every(r=>r.status===200 && r.etag && r.cache));
    const validator=baseline[3].etag;
    const conditional=await page.eval(`fetch('/api/v1/works/${work}/publication',{cache:'no-store',headers:{'If-None-Match':${JSON.stringify(validator)}}}).then(async r=>[r.status,await r.text()])`);
    assert.deepEqual(conditional,[304,'']);
    assert.equal(await membership(slug(root)),true);
    assert.equal(await membership(slug(mother)),false);
    assert.equal(await membership(slug(family)),false);
    await overrides(youth,'exclude');await overrides(kin,'add');
    assert.deepEqual(new Set((await wire()).effective),new Set([mother,kin]),'effective set after exclude and add');
    await reader(['Tình thân'],['Tình mẹ','Tuổi thơ']);await view();
    await overrides(mother,'add');assert.equal(await membership(slug(mother)),true);assert.equal(await membership(slug(family)),true);
    await reader(['Tình mẹ'],['Tuổi thơ']);await view();
    await overrides(mother,'exclude');assert.equal(await membership(slug(mother)),false);
    await overrides(mother,'clear');assert.ok((await wire()).effective.includes(mother));assert.equal(await membership(slug(mother)),false);
    await overrides(youth,'clear');assert.ok((await wire()).effective.includes(youth));
    for(const preset of ['unknown','six','malformed','timeout','429']){
      const job=await run(preset,[],'failed');
      assert.equal(job.attempts,['timeout','429'].includes(preset)?3:1);
      assert.deepEqual(new Set((await wire()).shadow),new Set([mother,youth]));
    }
    await run('empty');assert.deepEqual((await wire()).shadow,[]);
    const lateId = await submit('late', []);
    await waitJob(lateId, 'running', 'late');
    sql("UPDATE taxonomy_fixture_grants SET enabled=false");sql("UPDATE taxonomy_fixture_grants SET enabled=true");
    await waitJob(lateId, 'stale', 'late');
    assert.equal(sql("SELECT count(*) FROM taxonomy_jobs WHERE state='stale'"),'1');

    // Grow a real catalog past the page cap with the operator CLI. The linked child must
    // still be selected in SSR and after hydration even though the first page omits it.
    for (let n = 0; n < 201; n++) child(family, 'Ánh ' + String(n).padStart(3, '0'));
    const branchPath = '/api/v1/tags?parent=' + encodeURIComponent(slug(family));
    const branchReply = await get(page, branchPath);
    assert.equal(branchReply.status, 200);
    const firstBranchPage = JSON.parse(branchReply.body);
    assert.equal(firstBranchPage.tags.length, 200);
    assert.ok(firstBranchPage.truncated && firstBranchPage.next_cursor);
    assert.ok(!firstBranchPage.tags.some(tag => tag.tag_id === mother));
    const deepLink = base + '/?tag=' + encodeURIComponent(slug(mother));
    const ssr = await fetch(deepLink);
    assert.equal(ssr.status, 200);
    assert.ok((await ssr.text()).includes(`id="dock-tag-${mother}"`), 'SSR pins the child from a later page');
    await page.goto(deepLink);
    await page.waitFor("document.documentElement.dataset.hydrated==='true' && document.querySelector('#open-tag-filters')", 'large branch hydrated');
    await page.click('#open-tag-filters');
    await page.waitFor(`document.querySelector('#tag-picker[open] #modal-tag-${mother}[aria-current=true]')`, 'later-page child stays selected');

    console.log('PASS taxonomy Playground: real Identity/worker/PG, reload, 5 invalid/retry presets, empty, late, CAS overrides, Reader DOM, parent/child Search, DTO/page 2/ETag/cache equality and pinned child beyond cap');
  } finally {
    if(worker.exitCode===null && worker.signalCode===null){const done=once(worker,'exit');worker.kill('SIGTERM');await done;}
  }
}
