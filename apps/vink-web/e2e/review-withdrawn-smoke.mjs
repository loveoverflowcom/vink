import { reviewImages } from './review-images-smoke.mjs';
// O-17@r2 / MOD-10 / PUB-07 browser checks against the real App and scratch PostgreSQL.
// Loopback Product fixtures and a signed-in Staff admin share the scratch database.
// Every state change goes through
// the real HTTP API: the author publishes a new work while automation is paused, the admin
// approves it from the human queue, a scoped moderator rejects it, the author appeals and
// the admin reverses. One real appeal response is held briefly for the pending-action check;
// no response is fabricated.

import { captureRequest, holdAnswer } from './auth-browser-network.mjs';

const TITLE = 'O-17 [Mẫu] Bài thơ sẽ bị gỡ';
const LINE = 'Dòng thơ chỉ có trong bản sẽ bị gỡ.';
const SOURCE = '# ' + TITLE + '\n\n' + LINE;
const COMMENT = 'O-17 [Mẫu] Nhận xét đã duyệt vẫn ở lại sau khi bản bị gỡ.';
const NOTICE = 'Bản này đã bị gỡ sau khi kiểm duyệt.';
const publicationMetadata = /<meta[^>]+(?:property|name)="(?:og:[^"]+|twitter:[^"]+|description)"|<script[^>]+type="application\/ld\+json"|<link[^>]+rel="canonical"/;

async function api(actor, path, init = {}) {
  const headers = { 'Content-Type': 'application/json', ...(init.headers ?? {}) };
  const response = actor.fetch
    ? await actor.fetch(path, { ...init, headers })
    : await fetch(`${actor.base}${path}`, { ...init, headers: { ...headers, Origin: actor.base } });
  const text = await response.text();
  let body = null;
  try { body = text ? JSON.parse(text) : null; } catch { body = text; }
  return { status: response.status, cache: response.headers.get('cache-control'), body };
}

async function historyAX(page, selector) {
  const {root} = await page.send('DOM.getDocument');
  const {nodeId} = await page.send('DOM.querySelector', {nodeId:root.nodeId, selector});
  const {nodes} = await page.send('Accessibility.getPartialAXTree', {nodeId, fetchRelatives:false});
  const node = nodes.find(item => !item.ignored);
  return {name:node?.name?.value, expanded:node?.properties?.find(property => property.name === 'expanded')?.value?.value};
}

export async function reviewWithdrawnPage(page, { args, staff, check, openPage, captureMatrix }) {
  console.log('O-17@r2 review-withdrawn page (author + admin fixtures, real API):');
  const author = { base: args['author-base'] };
  const admin = { base: args.base };
  const reviewer = { base: args['reviewer-base'] };
  if (!reviewer.base) throw new Error('missing --reviewer-base');
  if (!author.base) throw new Error('missing --author-base');
  const post = (actor, path, body) => api(actor, path, { method: 'POST', body: JSON.stringify(body ?? {}) });

  // 1. The author writes and submits a new work while automation is paused (no evaluator).
  const automation = await api(staff, '/api/v1/staff/moderation/automation');
  check(automation.status === 200, 'the admin fixture reads the automation mode');
  if (automation.body.mode !== 'paused') {
    const paused = await post(staff, '/api/v1/staff/moderation/automation/mode', { expected_version: automation.body.version, mode: 'paused', reason: 'verify web O-17' });
    check(paused.status === 200 && paused.body.mode === 'paused', 'the admin pauses automation with a reason');
  }
  const { work, revision } = await publishFixture(author, admin, staff, post, check);

  // A comment from the author, approved by the admin (a comment moderator grant from the
  // endorsement phase), stays after the rejection.
  const comment = await post(author, `/api/v1/works/${work}/discussion/comments`, { target_id: null, body: COMMENT, command_key: crypto.randomUUID() });
  check(comment.status === 201, 'the author leaves a comment for review');
  const comments = await api(staff, '/api/v1/staff/moderation/comments');
  const item = comments.body.items.find((entry) => entry.comment_id === comment.body.comment_id);
  const decided = await post(staff, `/api/v1/staff/moderation/comments/${comment.body.comment_id}/decisions`, { expected_version: item.version, action: 'approve' });
  check(decided.status === 200, 'the comment is approved');
  const endorsed = await api(admin, `/api/v1/works/${work}/discussion/comments/${comment.body.comment_id}/endorsement/me`, {
    method: 'PUT',
    body: JSON.stringify({ command_key: crypto.randomUUID(), expected_order: 1, endorsed: true }),
  });
  check(endorsed.status === 200 && endorsed.body.summary?.count === 1, 'the approved comment has one confirmed endorsement before withdrawal');

  // 3. The reader page and Explore show the public work; the tab caches both.
  const readerPath = `/w/${work}/o-17-mau-bai-tho-se-bi-go`;
  await page.goto(`${admin.base}/`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('a[href^="/w/${work}"]')`, 'Explore lists the published work');
  await page.goto(`${admin.base}${readerPath}`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('#reader-paper')?.textContent.includes(${JSON.stringify(LINE)})`, 'the reader shows the body');

  const publicSsr = await fetch(`${admin.base}${readerPath}`);
  check(publicSsr.status === 200 && publicationMetadata.test(await publicSsr.text()), 'public Reader exposes publication metadata');
  const readerEtag = publicSsr.headers.get('etag');
  // The admin grants a third fixture principal Works authority. That moderator rejects;
  // an admin verdict would be final and could not be appealed (MOD-10).
  const grant = await post(staff, '/api/v1/staff/moderation/grants', { grantee_kind: 'principal', grantee_id: '77777777-7777-4777-8777-777777777777', capability: 'works', scope_kind: 'work', scope_work_id: work, expires_at: null });
  check(grant.status === 422, 'a scoped Works grant is refused');
  const opened = await post(reviewer, `/api/v1/moderation/works/${work}/revisions/${revision}/cases`);
  check(opened.status === 201, 'the moderator opens a case on the public revision');
  const claimed = await post(reviewer, `/api/v1/moderation/works/cases/${opened.body.case_id}/claim`, { expected_version: 1 });
  const rejected = await post(reviewer, `/api/v1/moderation/works/cases/${opened.body.case_id}/conclude`, { expected_version: claimed.body.version, verdict: 'rejected', reason: 'Cần xem lại chính sách' });
  check(rejected.status === 200, 'the moderator rejects the public revision');

  // 5. The public API: the old snapshot is gone, the reader read model is the notice.
  const publication = await api(admin, `/api/v1/works/${work}/publication`);
  check(publication.status === 404, 'GET …/publication answers 404 at once');
  const reader = await api(admin, `/api/v1/works/${work}/reader`);
  check(reader.status === 200 && reader.body.status === 'review_withdrawn' && reader.cache === 'no-store' && !JSON.stringify(reader.body).includes(TITLE), 'GET …/reader answers review_withdrawn, no-store, without the title');

  // 6. SSR of the old URL.
  const response = await fetch(`${admin.base}${readerPath}`, readerEtag ? {headers:{'If-None-Match':readerEtag}} : {});
  const html = await response.text();
  check(response.status === 200, 'the old URL answers 200');
  check((response.headers.get('cache-control') ?? '').includes('no-store'), 'the old URL is no-store');
  check(/<meta[^>]+name="robots"[^>]+content="noindex"/.test(html), 'the old URL is noindex');
  check(html.includes(NOTICE) && html.includes(COMMENT), 'SSR shows the notice and the approved comment');
  check(!html.includes(LINE) && !html.includes(TITLE) && !publicationMetadata.test(html),
    'withdrawn SSR carries no body, title, social or canonical metadata from the public revision');

  // 7. Opening the reader again in the same tab confirms with the server first, purges the tab
  // cache and removes the card from the cached Explore list.
  await page.goto(`${admin.base}/`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true'`, 'Explore again');
  await page.goto(`${admin.base}${readerPath}`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('[data-testid=reader-review-withdrawn]')`, 'the reader shows the notice');
  check(await page.eval(`!document.body.textContent.includes(${JSON.stringify(LINE)}) && document.querySelector('#reader-header h1')?.textContent.trim() === ${JSON.stringify(NOTICE)}`), 'the hydrated page shows the notice, never the body');
  check(await page.eval(`document.body.textContent.includes(${JSON.stringify(COMMENT)}) &&
    !document.querySelector('meta[property^="og:"],meta[name="description"],meta[name="twitter:card"],script[type="application/ld+json"],link[rel="canonical"]')`),
    'withdrawn CSR keeps discussion and does not restore publication metadata');
  async function checkReadOnly(state) {
    const id = comment.body.comment_id;
    const notice = '[data-testid=discussion-readonly-notice]';
    const label = `[data-endorsement-readonly="${id}"]`;
    await page.waitFor(`document.querySelector('${label}') && document.querySelector('#comments-mode')?.dataset.modeKind === 'system-locked'`, `${state}: read-only discussion ready`);
    check(await page.eval(`document.querySelector('${notice}').textContent.includes('Trang này chỉ đọc') &&
      document.querySelector('${label}').textContent.trim() === 'Ưng' &&
      !document.querySelector('${label}').closest('button, a, [role=button]') &&
      !document.querySelector('#root-composer, [id^="reply-composer-"], [id^="reply-to-"], [id^="endorse-comment-"], [id^="remove-comment-"], #discussion-mode-toggle, #reader-author-menu-trigger, #reader-author-menu [data-key="comments-mode"]')`),
      `${state}: another reader sees the static Ưng label without a count or write actions`);
    const summaries = await api(admin, `/api/v1/works/${work}/endorsements?comment_ids=${id}`);
    check(summaries.status === 404, `${state}: the hidden work's endorsement summary stays private`);
    await captureMatrix(page, state, notice, 'real-local-postgresql-with-approved-comment');
    await page.goto(`${author.base}${readerPath}`);
    const remove = `#remove-comment-${id}`;
    await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('${remove}')`, `${state}: the comment writer may remove their own comment`);
    await page.click(remove);
    await page.click(`#cancel-remove-comment-${id}`);
    check(await page.eval(`document.querySelector('#comment-${id} .vk-discussion-body')?.textContent === ${JSON.stringify(COMMENT)}`),
      `${state}: cancelling removal retains the approved comment`);
  }
  await checkReadOnly('review-withdrawn');
  await page.goto(`${admin.base}${readerPath}`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('#reader-return')`, 'reader revisits the withdrawn work');
  await page.click('#reader-return');
  await page.waitFor(`location.pathname === '/' && document.documentElement.dataset.hydrated === 'true'`, 'back to Explore');
  check(await page.eval(`!document.querySelector('a[href^="/w/${work}"]')`), 'Explore no longer lists the removed work');

  // 8. A new comment is refused by the server.
  const refused = await post(author, `/api/v1/works/${work}/discussion/comments`, { target_id: null, body: 'Bình luận mới.', command_key: crypto.randomUUID() });
  check(refused.status === 404, 'a new comment on the removed revision is refused at the server');

  // The old link opens the same Desk dialog via HTTP 301. The admin resolves the stored case.
  await page.goto(`${author.base}/ban-viet/${work}/kiem-duyet`, `${author.base}/desk?review=${work}`);
  await page.waitFor(`location.pathname === '/desk' && location.search === '?review=${work}' && document.querySelector('#desk-review').open && document.querySelector('[id^="start-appeal"]')`, 'legacy URL redirects to the author appeal action in Desk');
  await page.viewport(1280, 813);
  // QĐ-07: Sửa bài follows the server's own action_required for the current decision.
  const liveReview = await api(author, `/api/v1/works/${work}/publication/review`);
  const liveDecision = liveReview.body.decisions.find(d => d.revision_id === revision && d.is_current);
  const expectEdit = Boolean(liveDecision?.action_required) && !liveReview.body.appeals.some(a => a.revision_id === revision && a.decision_version === liveDecision.decision_version);
  const reviewLayout = await page.eval(`(() => {
    const dialog=document.querySelector('#desk-review'), title=document.querySelector('#desk-review-title'), close=document.querySelector('#desk-review-close');
    const status=document.querySelector('#desk-review-content .vk-review-status'), pub=document.querySelector('#review-publication'), name=document.querySelector('#review-work-title'), who=document.querySelector('.vk-review-responder');
    const reason=document.querySelector('#desk-review-content .vk-review-message'), action=document.querySelector('[id^="start-appeal"]'), edit=document.querySelector('#review-edit');
    const b=close.getBoundingClientRect(), s=status.getBoundingClientRect(), n=name.getBoundingClientRect(), m=reason.getBoundingClientRect(), c=action.getBoundingClientRect();
    const statusStyle=getComputedStyle(status), nameStyle=getComputedStyle(name);
    const linksText=[...document.querySelectorAll('#review-actions, .vk-review-more__links')].map(el => el.innerText).join(' ');
    return {header:title.textContent.trim(), statusSize:statusStyle.fontSize, nameSize:parseFloat(nameStyle.fontSize), nameWeight:nameStyle.fontWeight,
      sameRow:Math.abs((s.top+s.bottom)-(b.top+b.bottom))<12, clear:pub.getBoundingClientRect().right<=b.left+1, closeWidth:b.width, closeHeight:b.height, width:dialog.getBoundingClientRect().width,
      resultNamePublic:s.bottom<=n.top+1 && pub.getBoundingClientRect().bottom<=n.top+1,
      messageAfterName:m.top>=n.bottom-1, actionAfterMessage:c.top>=m.bottom-1, actionHeight:c.height,
      noField:!document.querySelector('[id^="appeal-reason"]'), filled:action.classList.contains('vk-ui-button--filled'), radius:parseFloat(getComputedStyle(action).borderRadius),
      message:reason.querySelector('.vk-review-message__text')?.textContent.trim(), who:[who?.dataset.source, who?.querySelector('#review-responder')?.innerText.trim(), who?.querySelectorAll('a').length],
      edit:edit?.getAttribute('href') ?? null, editFirst:!edit || Boolean(edit.compareDocumentPosition(action) & Node.DOCUMENT_POSITION_FOLLOWING),
      submitted:document.querySelector('#review-submitted')?.getAttribute('href'),
      submittedInMore:Boolean(document.querySelector('#review-more #review-submitted')), more:document.querySelector('#review-more-toggle').getBoundingClientRect().height,
      publicPage:Boolean(document.querySelector('#review-public-page')),
      strayDot:/(^|\\s)·(\\s|$)/.test(linksText),
      leaked:document.querySelector('#desk-review-content').innerText.includes(${JSON.stringify(revision)})};
  })()`);
  check(reviewLayout.header === 'Kiểm duyệt' && reviewLayout.nameSize === 26 && reviewLayout.nameWeight === '600' && reviewLayout.statusSize === '15px' &&
    reviewLayout.sameRow && reviewLayout.clear && reviewLayout.closeWidth >= 44 && reviewLayout.closeHeight >= 44 && reviewLayout.width === 480 &&
    reviewLayout.resultNamePublic && reviewLayout.messageAfterName && reviewLayout.actionAfterMessage &&
    reviewLayout.actionHeight >= 48 && reviewLayout.more >= 44 && reviewLayout.noField &&
    reviewLayout.filled === !expectEdit && reviewLayout.radius >= 24 && reviewLayout.message && !reviewLayout.strayDot && !reviewLayout.leaked,
    `#1372 AC-05 Desk overlay: chip, public state and Close on one row, 26px work title, response and pill actions in a 480px frame ${JSON.stringify(reviewLayout)}`);
  // The granted reviewer of this journey never opened a public profile.
  check(JSON.stringify(reviewLayout.who) === JSON.stringify(['moderator', 'Moderator', 0]) && liveDecision?.decided_by === 'moderator' && !('reviewer' in liveDecision),
    `#1372 AC-03 a Moderator without a public profile is the role alone, in the API and on screen ${JSON.stringify(reviewLayout.who)}`);
  check(reviewLayout.edit === (expectEdit ? `/desk/${work}` : null) && reviewLayout.editFirst &&
    reviewLayout.submitted === `/desk/${work}/revisions/${revision}` && reviewLayout.submittedInMore && !reviewLayout.publicPage,
    `#1372 AC-07 Sửa bài matches action_required (${expectEdit}); Xem thêm opens the submitted revision; a removed work has no Reader link ${JSON.stringify(reviewLayout)}`);
  // Keep the original decision visible in a second tab while the first files the appeal.
  const stale = await openPage();
  await stale.viewport(390, 844);
  await stale.goto(`${author.base}/desk?review=${work}`);
  await stale.waitFor("document.querySelector('[id^=start-appeal]')", 'second tab has the eligible decision');
  await stale.capture('desk-review-author-mobile');
  await page.send('Page.bringToFront');
  const appealPath = `/api/v1/works/${work}/revisions/${revision}/appeals`;
  const appealRequests = captureRequest(page, 'POST', appealPath);
  const heldAppeal = await holdAnswer(page, 'POST', appealPath);
  await page.click('[id^="start-appeal"]');
  await page.waitFor(`document.activeElement?.id?.startsWith('appeal-reason') && document.querySelector('[id^="cancel-appeal"]')`, '#477 Xem xét lại opens and focuses the optional reason with Hủy and Gửi');
  check(await page.eval(`(() => {
    const step=document.querySelector('#review-appeal'), send=document.querySelector('[id^="file-appeal"]'), cancel=document.querySelector('[id^="cancel-appeal"]');
    return Boolean(step) && !document.querySelector('#review-verdict').checkVisibility() && !document.querySelector('.vk-review__body').checkVisibility()
      && step.querySelector('#review-appeal-title')?.tagName === 'H3' && document.querySelector('#appeal-back')?.getBoundingClientRect().width >= 44
      && send.textContent.trim() === 'Gửi yêu cầu' && cancel.textContent.trim() === 'Hủy' && cancel.classList.contains('vk-ui-button--text')
      && Boolean(send.compareDocumentPosition(cancel) & Node.DOCUMENT_POSITION_FOLLOWING) && document.querySelector('#desk-review-title').checkVisibility();
  })()`), '#1003 QĐ-08 Xem xét lại replaces the dialog content with its step: back arrow, Gửi yêu cầu, then a text Hủy');
  const draftReason = 'Lý do đang soạn, có dấu tiếng Việt.';
  await page.typeAtEnd('textarea[id^="appeal-reason-"]', draftReason);
  await page.key('Escape');
  await page.waitFor(`document.querySelector('#desk-review').open && !document.querySelector('#review-appeal') && document.activeElement?.id?.startsWith('start-appeal')`,
    '#1003 QĐ-08 Escape in the step returns to the result, keeps the dialog open and focuses Xem xét lại');
  await page.click('[id^="start-appeal"]');
  await page.waitFor(`document.activeElement?.id?.startsWith('appeal-reason') && document.activeElement.value === ${JSON.stringify(draftReason)}`,
    '#1003 QĐ-08 the step reopens with the typed reason');
  await page.click('#appeal-back');
  await page.waitFor(`!document.querySelector('#review-appeal') && document.activeElement?.id?.startsWith('start-appeal')`, '#1003 QĐ-08 the back arrow returns to the result');
  check(appealRequests.count() === 0, '#1003 QĐ-08 leaving the step by Escape or the back arrow sends nothing');
  await page.click('[id^="start-appeal"]');
  await page.waitFor(`document.activeElement?.id?.startsWith('appeal-reason')`, 'reason step reopens for the reflow matrix');
  for (const width of [320, 390, 834, 1024, 1280, 1440]) for (const theme of ['light', 'dark']) for (const scale of [100, 150, 200]) {
    await page.viewport(width, 900);
    const field = await page.eval(`(async () => {
      document.documentElement.dataset.theme = ${JSON.stringify(theme)};
      document.documentElement.style.fontSize = '${scale}%';
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      const input = document.querySelector('textarea[id^="appeal-reason-"]');
      input.scrollIntoView({block:"nearest"});
      const box = input.getBoundingClientRect();
      const label = input.labels[0]?.getBoundingClientRect();
      const dialog = input.closest("dialog");
      const frame = dialog.getBoundingClientRect();
      return {
        named: input.labels[0]?.textContent.trim() === "Lý do (không bắt buộc)",
        fits: label?.bottom <= box.top + 1 && box.left >= frame.left && box.right <= frame.right &&
          dialog.scrollWidth <= dialog.clientWidth + 1 && document.documentElement.scrollWidth <= innerWidth,
        height: box.height, focused: document.activeElement === input,
      };
    })()`);
    check(field.named && field.fits && field.height >= 44 && field.focused,
      `#921 appeal reason reflows at ${width}px ${theme} ${scale}% ${JSON.stringify(field)}`);
    await page.capture(`appeal-reason-${width}-${theme}-${scale}`, {
      textScale: scale, requiredTargets: ['textarea[id^="appeal-reason-"]'],
    });
  }
  await page.viewport(1280, 813);
  await page.eval("document.documentElement.style.fontSize = ''; delete document.documentElement.dataset.theme");
  await page.click('[id^="cancel-appeal"]');
  await page.waitFor(`!document.querySelector('[id^="appeal-reason"]') && document.activeElement?.id?.startsWith('start-appeal')`, '#477 Hủy closes the field and returns focus to Xem xét lại');
  check(appealRequests.count() === 0, '#477 opening and cancelling the field sends nothing');
  // QĐ-08: Escape on the step goes back first; only the next Escape closes the dialog.
  await page.click('[id^="start-appeal"]');
  await page.waitFor(`document.activeElement?.id?.startsWith('appeal-reason')`, 'reason step opens before the double Escape');
  await page.key('Escape');
  await page.waitFor(`document.querySelector('#desk-review').open && document.activeElement?.id?.startsWith('start-appeal')`, '#1003 QĐ-08 the first Escape only leaves the step');
  await page.key('Escape');
  await page.waitFor(`!document.querySelector('#desk-review').open && location.search === ''`, '#1003 QĐ-08 the second Escape closes the dialog');
  check(appealRequests.count() === 0, '#1003 QĐ-08 the double Escape sends nothing');
  await page.goto(`${author.base}/desk?review=${work}`);
  await page.waitFor(`document.querySelector('#desk-review').open && document.querySelector('[id^="start-appeal"]')`, 'the dialog reopens for the real appeal');
  await page.click('[id^="start-appeal"]');
  await page.waitFor(`document.querySelector('[id^="file-appeal"]')`, '#477 reason field reopens');
  await page.click('[id^="file-appeal"]');
  check([200, 201].includes(await heldAppeal.held()), '#706 the real appeal response is held while the action is pending');
  check(await page.eval(`(() => { const b=document.querySelector('[id^="file-appeal"]'); return b?.getAttribute('aria-disabled') === 'true' && b?.getAttribute('aria-busy') === 'true'; })()`),
    '#706 pending appeal exposes disabled and busy states');
  check(await page.eval(`(() => {
    const field = document.querySelector('textarea[id^="appeal-reason-"]');
    return field?.readOnly && !field.disabled && field.closest(".vk-ui-field").dataset.mode === "read-only";
  })()`), '#921 pending appeal keeps the native reason selectable and read-only');
  const appealPoint = await page.eval(`(() => { const r=document.querySelector('[id^="file-appeal"]').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await page.send('Input.dispatchMouseEvent', {type:'mousePressed',button:'left',clickCount:1,...appealPoint});
  await page.send('Input.dispatchMouseEvent', {type:'mouseReleased',button:'left',clickCount:1,...appealPoint});
  check(appealRequests.count() === 1, '#706 a second pointer press while pending sends no duplicate appeal');
  await heldAppeal.finish(false, true);
  appealRequests.close();
  await page.waitFor(`document.querySelector('#desk-review-content')?.textContent.includes('Đang xem xét lại')`, 'appeal recorded');
  check(await page.eval(`!document.querySelector('#desk-review-content :is([id^=file-appeal],[id^=start-appeal],[id^=appeal-reason])')`), 'receipt replaces the appeal action');
  const appealQueue = await api(staff, '/api/v1/staff/moderation/appeals');
  const appeal = appealQueue.body.find(a => a.work_id === work);
  check(appeal?.state === 'open', 'admin queue contains the actual recorded appeal');
  await page.viewport(390, 844);
  const conclusion = await post(staff, `/api/v1/staff/moderation/appeals/${appeal.id}/conclude`, {
    expected_decision_version: appeal.decision_version, verdict: 'reverse', reason: 'Đã xem xét lại, bản này phù hợp',
  });
  check(conclusion.status === 200, 'the admin reverses the recorded appeal');
  check((await api(admin, `/api/v1/works/${work}/publication`)).status === 200, 'appeal reversal republishes the exact current intent');

  // A notification for the earlier rejection retains its identity after the reversal.
  const historicalPath = `/desk?review=${work}&revision=${revision}&decision=${appeal.decision_version}`;
  const deskHtml = await fetch(`${author.base}${historicalPath}`);
  check(deskHtml.headers.get('cache-control') === 'no-store' && deskHtml.headers.get('x-robots-tag') === 'noindex, nofollow' && /name="robots"[^>]+content="noindex, nofollow"/.test(await deskHtml.clone().text()), 'private Desk SSR is no-store and noindex, nofollow');
  check(!(await deskHtml.text()).includes('Cần xem lại chính sách'), 'private reasons are absent from SSR');
  const reviewPath = `/api/v1/works/${work}/publication/review`;
  const ownReview = await api(author, reviewPath);
  const deniedReview = await api(admin, reviewPath);
  check(ownReview.status === 200 && ownReview.cache === 'no-store' &&
    ownReview.body.state.pointer?.revision_id === revision &&
    ownReview.body.decisions.some(d => d.revision_id === revision && d.decision_version === appeal.decision_version && !d.is_current && d.outcome === 'rejected') &&
    ownReview.body.decisions.some(d => d.revision_id === revision && d.is_current && d.outcome === 'approved') &&
    ownReview.body.appeals.some(a => a.id === appeal.id && a.decision_version === appeal.decision_version && a.state === 'reversed'),
    'the author review pairs the public pointer, exact decision history and resolved appeal');
  const concluded = ownReview.body.decisions.find(d => d.revision_id === revision && d.is_current);
  check(concluded.decided_by === 'admin' && !('reviewer' in concluded), `#1372 AC-01/02 the Admin who concluded the appeal is a source without a name ${JSON.stringify(concluded)}`);
  check(deniedReview.status === 404 && deniedReview.cache === 'no-store', 'another Product principal cannot read the private author review');
  // Presentation-only legacy fixture: retain the real response and appeal, but omit its
  // old decision record. This does not claim the real server returned legacy data.
  const legacyReview = structuredClone(ownReview.body);
  for (const entry of legacyReview.appeals) {
    delete entry.resulting_decision_version;
    delete entry.author_reason;
  }
  legacyReview.decisions = legacyReview.decisions.filter(d => !(d.revision_id === revision && d.decision_version === appeal.decision_version));
  const legacyListener = event => {
    if (event.sessionId !== page.sessionId || event.method !== 'Fetch.requestPaused') return;
    const {request, requestId} = event.params;
    if (request.method === 'GET' && new URL(request.url).pathname === reviewPath) {
      page.send('Fetch.fulfillRequest', {requestId, responseCode:200, responseHeaders:[{name:'Content-Type',value:'application/json'},{name:'Cache-Control',value:'no-store'}], body:Buffer.from(JSON.stringify(legacyReview)).toString('base64')}).catch(() => {});
    } else page.send('Fetch.continueRequest', {requestId}).catch(() => {});
  };
  page.cdp.listeners.push(legacyListener);
  await page.send('Fetch.enable', {patterns:[{urlPattern:`*${reviewPath}*`,requestStage:'Request'}]});
  try {
    await page.goto(`${author.base}/desk?review=${work}`);
    await page.waitFor("document.querySelector('#review-more-toggle')?.checkVisibility()", 'legacy fixture has meaningful history');
    await page.click('#review-more-toggle');
    check(await page.eval("document.querySelector('#desk-review-history').checkVisibility() && document.querySelector('#desk-review-history').innerText.includes('Đã chấp nhận xem xét lại') && !document.querySelector('#desk-review-history :is([id^=file-appeal],[id^=start-appeal])')"),
      '#706 labelled legacy fixture preserves the appeal without inventing another action');
    await page.capture('review-history-legacy-fixture');
  } finally {
    page.cdp.listeners = page.cdp.listeners.filter(item => item !== legacyListener);
    await page.send('Fetch.disable');
  }
  await page.goto(`${author.base}${historicalPath}`);
  await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes('Quyết định trước đây')`, 'an exact historical decision opens without looking up a Desk row');
  await page.waitFor(`document.activeElement?.id === 'desk-decision-back'`, 'exact decision places focus on its back link');
  check(await page.eval(`document.querySelector('#desk-review-content').innerText.includes('Cần xem lại chính sách')
    && document.querySelector('#desk-review-content').innerText.includes('Đã chấp nhận xem xét lại')
    && !document.querySelector('[id^="file-appeal"],[id^="start-appeal"],#review-edit')
    && document.querySelector('#review-superseded')?.textContent === 'Quyết định trước đây'
    && document.querySelector('#review-current-state')?.textContent === 'Bản này hiện đã được duyệt.'`), '#1003 AC-04 the old decision keeps its reason and resolved appeal, names the revision\'s current result and offers no action');
  const historySelector = '#desk-review-history';
  const historyToggle = '#review-more-toggle';
  const historyOpen = `Boolean(document.querySelector('${historySelector}')?.checkVisibility())`;
  check(await page.eval(`(() => { const d=document.querySelector('${historySelector}'), t=document.querySelector('${historyToggle}'); return d && !d.checkVisibility() && t.checkVisibility() && t.innerText.trim() === 'Xem thêm'
      && d.getAttribute('aria-labelledby') === 'desk-review-history-title' && document.querySelector('#desk-review-history-title').textContent === 'Các lần trước' && d.querySelectorAll('.vk-review-history__entry').length === 2; })()`),
    '#706 the first approval and the newer decision wait under Xem thêm for the old exact target');
  const historyPresentation = await page.eval(`(() => { const t=document.querySelector('${historyToggle}'), c=t.querySelector('.vk-review__chevron'); return {chevron:!!c.querySelector('[data-icon="expand-more"]'), height:t.getBoundingClientRect().height, rotation:new DOMMatrixReadOnly(getComputedStyle(c).transform).m11}; })()`);
  check(historyPresentation.chevron && historyPresentation.height >= 44 && historyPresentation.rotation > 0.99,
    `#477 exact history toggle is a full-size action with a collapsed chevron ${JSON.stringify(historyPresentation)}`);
  const collapsedAX = await historyAX(page, historyToggle);
  check(collapsedAX.name?.includes('Xem thêm') && collapsedAX.expanded === false,
    '#706 exact history exposes its name and collapsed state in Chrome AX');
  const historyRequests = await page.eval(`performance.getEntriesByType('resource').filter(r => new URL(r.name).pathname.endsWith('/publication/review')).length`);
  const historyLocation = await page.eval('location.href');
  await page.eval(`document.querySelector('${historyToggle}').focus()`);
  await page.key('Enter');
  await page.waitFor(historyOpen, 'Enter expands history');
  await page.waitFor(`new DOMMatrixReadOnly(getComputedStyle(document.querySelector('${historyToggle} .vk-review__chevron')).transform).m11 < -0.99`, '#706 expanded chevron rotates');
  const expandedAX = await historyAX(page, historyToggle);
  check(expandedAX.name?.includes('Thu gọn') && expandedAX.expanded === true,
    '#706 exact history exposes expanded state in Chrome AX');
  check(await page.eval(`document.querySelector('${historySelector}').innerText.includes('Đã duyệt') && document.querySelector('${historySelector}').querySelector('[data-review-revision]')?.dataset.reviewRevision === '${revision}' && !document.querySelector('${historySelector}').innerText.includes('${revision}') && !document.querySelector('${historySelector} :is([id^="file-appeal"],[id^="start-appeal"])')`),
    '#706 current newer decision remains visible without an unauthorized action');
  await page.capture('review-history-expanded');
  for (const width of [320, 390, 834, 1024, 1280, 1440]) for (const theme of ['light', 'dark']) for (const scale of [100, 150, 200]) {
    await page.viewport(width, 900);
    await page.eval(`document.documentElement.dataset.theme='${theme}'; document.documentElement.style.fontSize='${scale}%'`);
    check(await page.eval(`(async () => {
      await document.fonts.ready;
      const history = document.querySelector('${historySelector}');
      const content = document.querySelector('#desk-review-content');
      return history.checkVisibility() && history.innerText.includes('Đã duyệt') &&
        innerWidth === ${width} && document.documentElement.scrollWidth <= innerWidth + 1 &&
        [content, history].every(node => node.scrollWidth <= node.clientWidth + 1);
    })()`), `#706 exact history remains readable without horizontal overflow ${width}/${theme}/${scale}`);
    if (width === 1024) {
      await page.capture(`review-previous-exact-${width}-${theme}-${scale}`, {
        requiredTargets: ['#review-superseded', '#review-current-state'],
      });
    }
  }
  await page.viewport(390, 844);
  await page.eval(`document.documentElement.dataset.theme='light'; document.documentElement.style.fontSize=''`);
  await page.send('Emulation.setEmulatedMedia', {features:[{name:'prefers-reduced-motion',value:'reduce'}]});
  check(await page.eval(`getComputedStyle(document.querySelector('${historyToggle} .vk-review__chevron')).transitionProperty === 'none'`),
    '#706 history chevron respects reduced motion');
  await page.send('Emulation.setEmulatedMedia', {features:[]});
  await page.eval(`document.querySelector('${historyToggle}').focus()`);
  await page.key('Space');
  await page.waitFor(`!${historyOpen}`, 'Space collapses history');
  check((await historyAX(page, historyToggle)).expanded === false,
    '#706 exact history returns to collapsed state in Chrome AX');
  await page.eval(`document.querySelector('${historyToggle}').scrollIntoView({block:'center'})`);
  const touch = await page.eval(`(() => { const r=document.querySelector('${historyToggle}').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:true,maxTouchPoints:1});
  await page.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:[touch]});
  await page.send('Input.dispatchTouchEvent', {type:'touchEnd',touchPoints:[]});
  await page.waitFor(historyOpen, 'touch expands the history');
  await page.send('Emulation.setTouchEmulationEnabled', {enabled:false});
  check((await page.eval(`performance.getEntriesByType('resource').filter(r => new URL(r.name).pathname.endsWith('/publication/review')).length`)) === historyRequests,
    '#706 expanding and collapsing history makes no review request');
  check((await page.eval('location.href')) === historyLocation, '#706 history expansion does not change route');
  await page.eval(`document.querySelector('#desk-decision-back').focus()`);
  await page.key('Enter');
  await page.waitFor(`location.pathname === '/desk' && !location.search && !document.querySelector('#desk-decision-back')`, 'exact decision back link returns to Desk');
  await page.waitFor(`document.activeElement?.id === 'desk-title'`, '#706 keyboard return from exact decision focuses the Desk heading');
  await page.goto(`${admin.base}${historicalPath}`);
  await page.waitFor(`document.querySelector('#desk-review-content')?.innerText.includes('Không mở được tác phẩm')`, 'the same link cannot display another author’s decision');
  check(await page.eval(`!document.querySelector('#desk-review-content').textContent.includes('Cần xem lại chính sách')`), 'the denied detail shows no reason');

  // PUB-07: hiding a public work serves only the notice and eligible discussion.
  const beforeHide = await api(author, `/api/v1/works/${work}/publication/state`);
  const hidden = await post(author, `/api/v1/works/${work}/publication/set-private`, { command_key: crypto.randomUUID(), expected_generation: beforeHide.body.generation });
  check(hidden.status === 200, 'author makes the public work private');
  // This decision is now withdrawn. A deliberate press must reconcile the 409 by GET only.
  await stale.send('Page.bringToFront');
  await stale.eval('performance.clearResourceTimings()');
  await stale.click('[id^="start-appeal"]');
  await stale.waitFor(`document.querySelector('[id^="file-appeal"]')`, 'stale tab opens the reason field');
  await stale.click('[id^="file-appeal"]');
  await stale.waitFor("document.querySelector('#desk-review-feedback')?.textContent.includes('Quyết định đã thay đổi') && document.querySelector('#desk-review-content article') && !document.querySelector('[id^=file-appeal],[id^=start-appeal]')", 'stale appeal reads the new state');
  const requests = await stale.eval("performance.getEntriesByType('resource').map(r => ({path:new URL(r.name).pathname,status:r.responseStatus}))");
  check(requests.filter(r => r.path.endsWith('/appeals')).length === 1 &&
    requests.some(r => r.path.endsWith('/appeals') && r.status === 409) &&
    requests.filter(r => r.path.endsWith('/publication/review') && r.status === 200).length === 1,
    'withdrawal wins over the stale tab: one refused POST, one authoritative GET');
  await stale.send('Page.close');
  await page.send('Page.bringToFront');
  const hiddenReader = await api(admin, `/api/v1/works/${work}/reader`);
  check(JSON.stringify(Object.keys(hiddenReader.body).sort()) === JSON.stringify(['status','work_id']) && hiddenReader.body.status === 'hidden' && hiddenReader.cache === 'no-store', 'hidden reader exposes no author or manuscript metadata');
  const hiddenResponse = await fetch(`${admin.base}${readerPath}`);
  const hiddenHtml = await hiddenResponse.text();
  check(hiddenResponse.status === 200 && hiddenResponse.headers.get('cache-control') === 'no-store' && /name="robots"[^>]+content="noindex"/.test(hiddenHtml), 'hidden SSR is 200, no-store and noindex');
  check(hiddenHtml.includes('Nội dung đã được ẩn') && hiddenHtml.includes(COMMENT) &&
    !hiddenHtml.includes(TITLE) && !hiddenHtml.includes(LINE) && !publicationMetadata.test(hiddenHtml),
    'hidden SSR keeps the comment without title, body or publication metadata');
  await page.goto(`${admin.base}${readerPath}`);
  await page.waitFor(`document.querySelector('[data-testid=reader-hidden]') && document.documentElement.dataset.hydrated === 'true'`, 'hidden hydrated reader');
  check(await page.eval("!document.querySelector('#reader-header .vk-ui-bot-badge, #reader-author')"),
    'self-hidden Reader has no author link or Bot label');
  await checkReadOnly('author-hidden');
  await page.capture('reader-hidden-mobile');
  const blocked = await post(author, `/api/v1/works/${work}/discussion/comments`, { body: 'Không ghi mới', command_key: crypto.randomUUID() });
  check(blocked.status === 409 && blocked.body.error.code === 'hidden_read_only', 'hidden page rejects new comments');
  const reopen = await api(author, `/api/v1/works/${work}/publication/state`);
  check((await post(author, `/api/v1/works/${work}/publication/request-public`, { command_key: crypto.randomUUID(), revision_id: revision, expected_generation: reopen.body.generation })).status === 200, 'author republishes the approved snapshot');
  check((await api(admin, `/api/v1/works/${work}/reader`)).body.status === 'published', 'republication replaces the hidden notice');

  // On a publicly addressable tombstone, the same lawful comment stays readable
  // and only its writer can remove it. Then check both HTTP readers again.
  const beforeDelete = await api(author, `/api/v1/works/${work}/publication/state`);
  const deleted = await post(author, `/api/v1/works/${work}/delete`, {
    command_key:crypto.randomUUID(), expected_generation:beforeDelete.body.generation,
  });
  check(deleted.status === 200 && deleted.body.outcome === 'deleted', 'work owner deletes the republished work');
  const tombstone = await api(admin, `/api/v1/works/${work}/reader`);
  check(tombstone.status === 200 && tombstone.cache === 'no-store' &&
    tombstone.body.status === 'author_deleted' && Object.keys(tombstone.body).length === 2,
    'typed tombstone omits the byline and publication metadata');
  await page.goto(`${admin.base}${readerPath}`);
  await page.waitFor("document.querySelector('[data-testid=reader-author-deleted]') && document.documentElement.dataset.hydrated === 'true'", 'tombstone reader hydrated with real approved comment');
  await checkReadOnly('author-deleted');
  const commentId = comment.body.comment_id;
  await page.click(`#remove-comment-${commentId}`);
  await page.click(`#confirm-remove-comment-${commentId}`);
  await page.waitFor(`!document.querySelector('#comment-${commentId} .vk-discussion-body')?.textContent.includes(${JSON.stringify(COMMENT)})`,
    'confirmed own comment removal updates the tombstone');
  const afterRemoval = await (await fetch(`${admin.base}${readerPath}`)).text();
  check(!afterRemoval.includes(COMMENT) && !publicationMetadata.test(afterRemoval),
    'another reader no longer receives the removed comment or old metadata');

  await reviewImages(page, author.base, check);
  await withdrawWithPendingRevision(page, author, admin, staff, post, check);

  // Leave automation enabled for later phases.
  const now = await api(staff, '/api/v1/staff/moderation/automation');
  const enabled = await post(staff, '/api/v1/staff/moderation/automation/mode', { expected_version: now.body.version, mode: 'enabled', reason: 'verify web O-17 done' });
  check(enabled.status === 200, 'the admin re-enables automation');

}

async function publishFixture(author, admin, staff, post, check) {
  const draft = await post(author, '/api/v1/drafts', {work_id: crypto.randomUUID(), document: {format: 'markdown', source: 'Mưa'}});
  check(draft.status === 201, 'the author creates a draft');
  const work = draft.body.work_id;
  const { revision, version } = await submitSnapshot(author, work, draft.body.version, SOURCE, post, check);

  // 2. The admin approves it from the human queue.
  const queue = await api(staff, '/api/v1/staff/moderation/works/queue');
  const queued = queue.body.find((c) => c.work_id === work && c.revision_id === revision);
  check(queued?.origin === 'automation_paused', 'a paused submission waits in the human queue');
  const detail = await api(staff, `/api/v1/staff/moderation/works/cases/${queued.id}`);
  check(detail.status === 200 && detail.body.document.source === SOURCE, 'the reviewer reads the exact submitted snapshot');
  const casePath = `/api/v1/moderation/works/cases/${queued.id}`;
  const denied = await post(author, casePath + '/claim', { expected_version: detail.body.version });
  check([403, 404].includes(denied.status), 'the author cannot claim their own review case');
  const staffCasePath = `/api/v1/staff/moderation/works/cases/${queued.id}`;
  const claim = await post(staff, staffCasePath + '/claim', { expected_version: detail.body.version });
  check(claim.status === 200, 'the authorized admin claims the exact queued case');
  const approval = await post(staff, staffCasePath + '/conclude', { expected_version: claim.body.version, verdict: 'approved', reason: 'Duyệt bản đã gửi' });
  check(approval.status === 200 && (await api(admin, `/api/v1/works/${work}/publication`)).status === 200, 'the authorized conclusion publishes the revision');

  return { work, revision, version };
}

// #1281 AC-05: use a separate work so the single-revision appeal above remains covered.
async function withdrawWithPendingRevision(page, author, reader, staff, post, check) {
  const { work, revision, version } = await publishFixture(author, reader, staff, post, check);
  const url = `${reader.base}/w/${work}/o-17-mau-bai-tho-se-bi-go`;
  const pendingTitle = 'Bản hai chưa công khai';
  const pendingLine = 'Dòng riêng chỉ có ở bản hai.';
  const reason = 'Thu hồi riêng bản đầu vì vi phạm.';
  const { revision: pending } = await submitSnapshot(author, work, version, `# ${pendingTitle}\n\n${pendingLine}`, post, check);
  check(pending !== revision, '#1281 second snapshot is distinct');
  await page.goto(url);
  await page.waitFor(`document.querySelector('#reader-paper')?.innerText.includes('${LINE}')`, '#1281 original URL still shows revision one');

  const moderation = `/api/v1/staff/moderation/works/${work}`;
  const target = await api(staff, moderation + '/post-review');
  check(target.status === 200 && target.body.expected_revision_id === revision, '#1281 Staff targets revision one');
  const removed = await post(staff, moderation + '/unpublish', {
    expected_revision_id: revision, expected_decision_version: target.body.expected_decision_version, reason,
  });
  check(removed.status === 200, '#1281 Staff withdraws revision one');

  const desk = `${author.base}/desk?review=${work}`;
  await page.goto(desk);
  await page.waitFor(`document.querySelector('#desk-review[open] #review-submitted')?.getAttribute('href') === '/desk/${work}/revisions/${pending}'`,
    '#1281 Desk opens revision two');
  const status = "document.querySelector('#desk-review-content .vk-review-status__label').innerText";
  check(await page.eval(`${status} === 'Chờ duyệt' && !document.querySelector('#desk-review-content .vk-review-message__text')?.innerText.includes('${reason}')`),
    '#1281 revision two is pending without the withdrawal reason');
  await page.capture('desk-pending-second');
  await page.goto(`${desk}&revision=${revision}&decision=${removed.body.decision_version}`);
  await page.waitFor(`document.querySelector('#desk-review-content .vk-review-message__text')?.innerText === '${reason}'`,
    '#1281 author sees the withdrawal reason on revision one');
  check(await page.eval(`${status} === 'Từ chối' && document.querySelector('#review-submitted')?.getAttribute('href') === '/desk/${work}/revisions/${revision}'`),
    '#1281 rejection belongs to revision one');
  await page.capture('desk-withdrawn-first');

  const response = await fetch(url);
  const html = await response.text();
  await page.goto(url);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.body.innerText.includes('${NOTICE}')`,
    '#1281 old URL shows the withdrawal notice');
  const dom = await page.eval('document.documentElement.outerHTML');
  check(response.ok && html.includes(NOTICE) && [TITLE, LINE, pendingTitle, pendingLine, reason].every(
    text => !html.includes(text) && !dom.includes(text)),
    '#1281 neither SSR nor hydrated Reader discloses either manuscript or the reason');
  await page.capture('reader-withdrawn-pending-second');
}

async function submitSnapshot(author, work, version, source, post, check) {
  const path = `/api/v1/works/${work}`;
  const saved = await api(author, `/api/v1/drafts/${work}`, {
    method: 'PUT',
    body: JSON.stringify({ expected_version: version, document: {
      format: 'markdown', source,
    } }),
  });
  check(saved.status === 200, 'the author saves the draft');
  const tags = await api(author, `/api/v1/drafts/${work}/tags`);
  const snapshot = await post(author, path + '/snapshots', {
    command_key: crypto.randomUUID(), expected_draft_version: saved.body.version,
    expected_metadata_version: tags.body.version,
  });
  const revision = snapshot.body.revision_id;
  check(snapshot.status === 201 && Boolean(revision), 'the author captures the exact snapshot');
  const state = await api(author, path + '/publication/state');
  const submitted = await post(author, path + '/publication/request-public', {
    command_key: crypto.randomUUID(), revision_id: revision, expected_generation: state.body.generation,
  });
  check(submitted.status === 200, 'the author submits the snapshot');
  return { revision, version: saved.body.version };
}
