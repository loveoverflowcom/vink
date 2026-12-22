// M2 (#1201): one collection owner, three owned works + one foreign work, two collections,
// and public readers (including the owner on the public path). Each action is one commit.
// Metadata review is removed; owner toggles `private <-> public` directly with `version` CAS,
// and `edit` carries both `expectedVersion` and `expectedAudience`.
module collections {
  pure val owner = 1
  pure val ids = Set(1, 2)
  pure val works = Set(1, 2, 3, 4)
  pure def author(w: int): int = if (w == 4) 2 else owner
  pure val workStates = Set("private", "pending", "published", "candidate", "hidden", "withdrawn", "deleted")
  pure val audiences = Set("private", "public")

  pure def includes(items: List[int], w: int): bool = items.select(x => x == w).length() > 0
  pure def members(items: List[int]): Set[int] = works.filter(w => includes(items, w))

  type Collection = {
    life: str, items: List[int], orderVersion: int, metadata: int, version: int, audience: str,
  }
  pure val missing: Collection = {
    life: "missing", items: List(), orderVersion: 1, metadata: 1, version: 1, audience: "private",
  }
  type Command = {
    op: str, actor: int, collection: int, work: int, value: str, number: int, order: List[int],
  }
  pure def cmd(op: str, who: int, c: int, w: int, s: str, n: int, order: List[int]): Command =
    { op: op, actor: who, collection: c, work: w, value: s, number: n, order: order }
  pure def actionFor(op: str, who: int, c: int): Command = cmd(op, who, c, 0, "", 0, List())
  pure def work(w: int, state: str): Command = cmd("work", author(w), 0, w, state, 0, List())
  pure def memberAction(op: str, who: int, c: int, w: int): Command = cmd(op, who, c, w, "", 0, List())
  pure def edit(c: int, expectedVersion: int, expectedAudience: str, metadata: int): Command =
    cmd("edit", owner, c, metadata, expectedAudience, expectedVersion, List())
  pure def setAudience(c: int, expectedVersion: int, audience: str): Command =
    cmd("set_audience", owner, c, 0, audience, expectedVersion, List())
  pure def reorder(c: int, version: int, order: List[int]): Command =
    cmd("reorder", owner, c, 0, "", version, order)
  pure def read(c: int, anchor: int, previousProjection: List[int]): Command =
    cmd("page", 0, c, anchor, "", 0, previousProjection)

  var shelf: int -> Collection
  var workState: int -> str
  var active: bool
  var views: int -> List[int]
  var opened: Set[int]
  var related: int -> Set[int]
  var page: List[int]
  var context: List[int]  // one-based position, count, previous/next (0 = absent)
  var command: Command
  var outcome: str
  var cursor: int
  var before: int -> Collection
  var previousWorks: int -> str

  pure def body(ps: int -> str, w: int): bool =
    ps.get(w) == "published" or ps.get(w) == "candidate"
  pure def available(c: Collection, live: bool, mode: str): bool =
    live and c.life == "live" and (c.audience == "public" or mode == "private_leak")
  pure def listed(c: Collection, ps: int -> str, open: bool, mode: str): List[int] =
    c.items.select(w => if (mode == "or") open or body(ps, w) else open and body(ps, w))
  pure def adjacent(items: List[int], w: int): List[int] = {
    val found = items.indices().filter(i => items.nth(i) == w)
    if (found.size() == 0) List()
    else {
      val i = found.fold(0, (_, x) => x)
      List(i + 1, items.length(), if (i == 0) 0 else items.nth(i - 1),
        if (i + 1 == items.length()) 0 else items.nth(i + 1))
    }
  }

  action init = all {
    shelf' = ids.mapBy(_ => missing), workState' = works.mapBy(_ => "private"),
    active' = true, views' = ids.mapBy(_ => List()), opened' = Set(),
    related' = works.mapBy(_ => Set()), page' = List(), context' = List(),
    command' = actionFor("init", 0, 0), outcome' = "init", cursor' = 0,
    before' = ids.mapBy(_ => missing), previousWorks' = works.mapBy(_ => "private"),
  }

  action commit(c: Command, result: str, sh: int -> Collection, ps: int -> str,
      live: bool, returned: List[int], navigation: List[int], mode: str): bool = {
    val open = ids.filter(i => available(sh.get(i), live, mode))
    val projected = ids.mapBy(i => listed(sh.get(i), ps, open.contains(i), mode))
    all {
      shelf' = sh, workState' = ps, active' = live,
      views' = projected, opened' = open,
      related' = works.mapBy(w => ids.filter(i => includes(projected.get(i), w))),
      page' = returned, context' = navigation, command' = c, outcome' = result,
      cursor' = cursor + 1, before' = shelf, previousWorks' = workState,
    }
  }
  action update(c: Command, result: str, changed: Collection, mode: str): bool =
    commit(c, result, shelf.set(c.collection, changed), workState, active, List(), List(), mode)
  action keep(c: Command, result: str, mode: str): bool =
    commit(c, result, shelf, workState, active, List(), List(), mode)

  action dispatchWith(c: Command, mode: str): bool = {
    val target = if (ids.contains(c.collection)) shelf.get(c.collection) else missing
    val open = available(target, active, mode)
    val visible = listed(target, workState, open, mode)
    val mine = c.actor == owner and active and target.life == "live"
    if (c.op == "work")
      if (workState.get(c.work) == "deleted") keep(c, "work_unavailable", mode)
      else commit(c, "work_changed", shelf, workState.set(c.work, c.value), active, List(), List(), mode)
    else if (c.op == "retire")
      commit(c, "retired", shelf, workState, false, List(), List(), mode)
    else if (c.op == "create")
      if (c.actor != owner or not(active)) keep(c, "not_found", mode)
      else if (target.life != "missing") keep(c, "already_exists", mode)
      else update(c, "created", missing.with("life", "live"), mode)
    else if (c.op == "page")
      if (not(open)) keep(c, "not_found", mode)
      else if (c.work != 0 and (c.order != visible or not(includes(visible, c.work))))
        keep(c, "cursor_invalid", mode)
      else {
        val anchors = visible.indices().filter(i => visible.nth(i) == c.work)
        val start = if (c.work == 0) 0 else anchors.fold(0, (_, i) => i + 1)
        val result = if (start < visible.length()) List(visible.nth(start)) else List()
        commit(c, if (result == List()) "end" else "page", shelf, workState, active,
          result, List(), mode)
      }
    else if (c.op == "context")
      commit(c, "context", shelf, workState, active, List(), adjacent(visible, c.work), mode)
    else if (not(mine)) keep(c, "not_found", mode)
    else if (c.op == "add")
      if (author(c.work) != c.actor) keep(c, "foreign_work", mode)
      else if (workState.get(c.work) == "deleted") keep(c, "work_unavailable", mode)
      else if (includes(target.items, c.work)) keep(c, "unchanged", mode)
      else update(c, "added", { ...target, items: target.items.append(c.work),
        orderVersion: target.orderVersion + 1 }, mode)
    else if (c.op == "remove")
      if (not(includes(target.items, c.work))) keep(c, "unchanged", mode)
      else update(c, "removed", { ...target, items: target.items.select(w => w != c.work),
        orderVersion: target.orderVersion + 1 }, mode)
    else if (c.op == "reorder")
      if (c.number != target.orderVersion) keep(c, "order_conflict", mode)
      else if (c.order == target.items) keep(c, "unchanged", mode)
      else if (c.order.length() != target.items.length() or members(c.order) != members(target.items))
        keep(c, "invalid_order", mode)
      else update(c, "reordered", { ...target, items: c.order, orderVersion: target.orderVersion + 1 }, mode)
    else if (c.op == "edit")
      if ((c.number != target.version or c.value != target.audience) and mode != "stale_audience")
        keep(c, "metadata_conflict", mode)
      else if (c.work == target.metadata) keep(c, "unchanged", mode)
      else update(c, "edited", { ...target, metadata: c.work, version: target.version + 1 }, mode)
    else if (c.op == "set_audience")
      if (c.number != target.version) keep(c, "metadata_conflict", mode)
      else if (c.value == target.audience) keep(c, "unchanged", mode)
      else update(c, if (c.value == "public") "published" else "closed",
        { ...target, audience: c.value, version: target.version + 1 }, mode)
    else
      update(c, "deleted", { ...target, life: "deleted", items: List(), audience: "private" }, mode)
  }
  action dispatch(c: Command): bool = dispatchWith(c, "normal")

  action step = {
    nondet a = Set(0, 1, 2).oneOf()
    nondet c = ids.oneOf()
    nondet w = works.oneOf()
    nondet s = workStates.oneOf()
    nondet aud = audiences.oneOf()
    val target = shelf.get(c)
    any {
      dispatch(actionFor("create", a, c)), dispatch(work(w, s)),
      dispatch(setAudience(c, target.version, aud)),
      dispatch(setAudience(c, target.version - 1, aud)),
      dispatch(memberAction("add", a, c, w)), dispatch(memberAction("remove", a, c, w)),
      dispatch(reorder(c, target.orderVersion, target.items.foldl(List(), (xs, x) => List(x).concat(xs)))),
      dispatch(reorder(c, target.orderVersion - 1, List(w))),
      dispatch(edit(c, target.version, target.audience, w)),
      dispatch(edit(c, target.version, if (target.audience == "public") "private" else "public", w)),
      dispatch(edit(c, target.version - 1, target.audience, w)),
      dispatch(read(c, w, views.get(c))), dispatch(read(c, 0, List())),
      dispatch(memberAction("context", 0, c, w)), dispatch(actionFor("delete", a, c)),
      dispatch(actionFor("retire", 0, 0)),
    }
  }

  pure val privacyScenario = List(
    actionFor("create", 2, 1), actionFor("create", 1, 1), read(2, 0, List()),
    memberAction("add", 1, 1, 1), memberAction("add", 1, 1, 2), memberAction("add", 1, 1, 3),
    memberAction("add", 1, 1, 3), memberAction("add", 1, 1, 4), memberAction("remove", 2, 1, 1),
    read(1, 0, List()), work(1, "published"), read(1, 0, List()),
    setAudience(1, 1, "public"), read(1, 0, List()), work(1, "candidate"), read(1, 0, List()),
    work(3, "published"), memberAction("context", 0, 1, 1), memberAction("context", 0, 1, 2),
    reorder(1, 4, List(3, 2, 1)), reorder(1, 4, List(1, 2, 3)),
    reorder(1, 5, List(1, 1, 3)), memberAction("context", 0, 1, 1),
    read(1, 3, List(1, 3)), read(1, 3, List(3, 1)),
    work(3, "withdrawn"), read(1, 3, List(3, 1)), work(1, "hidden"), read(1, 0, List()),
    actionFor("create", 1, 2), memberAction("add", 1, 2, 1),
    setAudience(2, 1, "public"), work(1, "published"), memberAction("context", 0, 2, 1),
    memberAction("remove", 1, 1, 1), work(1, "deleted"), memberAction("add", 1, 1, 1),
    read(2, 0, List()), actionFor("delete", 1, 1), read(1, 0, List()),
  )
  pure val audienceScenario = List(
    actionFor("create", 1, 1), actionFor("create", 1, 2),
    setAudience(1, 1, "public"), setAudience(1, 2, "public"),
    edit(1, 1, "public", 2), edit(1, 2, "private", 2),
    edit(1, 2, "public", 2), edit(1, 3, "public", 2), read(1, 0, List()),
    setAudience(1, 1, "private"), setAudience(1, 3, "private"), read(1, 0, List()),
    edit(1, 4, "public", 3), edit(1, 4, "private", 3),
    setAudience(1, 5, "public"), read(1, 0, List()),
    setAudience(2, 1, "public"), actionFor("delete", 1, 2), read(2, 0, List()),
    actionFor("create", 1, 2), actionFor("retire", 0, 0),
    read(1, 0, List()), edit(1, 5, "public", 3),
  )
  action privacyStep = all { cursor < privacyScenario.length(), dispatch(privacyScenario.nth(cursor)) }
  action audienceStep = all { cursor < audienceScenario.length(), dispatch(audienceScenario.nth(cursor)) }

  pure val orLeak = List(actionFor("create", 1, 1), memberAction("add", 1, 1, 1), work(1, "published"))
  pure val privateLeak = List(actionFor("create", 1, 1))
  pure val staleAudienceLeak = List(actionFor("create", 1, 1), setAudience(1, 1, "public"), edit(1, 1, "private", 2))
  action mutatedOrStep = all {
    cursor < orLeak.length(), dispatchWith(orLeak.nth(cursor), "or")
  }
  action mutatedPrivateLeakStep = all {
    cursor < privateLeak.length(), dispatchWith(privateLeak.nth(cursor), "private_leak")
  }
  action mutatedAudienceStep = all {
    cursor < staleAudienceLeak.length(), dispatchWith(staleAudienceLeak.nth(cursor), "stale_audience")
  }

  def mayRead(c: int): bool = {
    val x = shelf.get(c)
    active and x.life == "live" and x.audience == "public"
  }
  val closedCollectionLeaksNothing = ids.forall(c => mayRead(c) or
    (views.get(c) == List() and works.forall(w => not(related.get(w).contains(c)))))
  val publicAudienceOnly = opened.forall(c => mayRead(c))
  val eligiblePublicEmptyStillOpens = ids.forall(c => opened.contains(c) == mayRead(c))
  val exactOrderedProjection = ids.forall(c =>
    views.get(c) == (if (mayRead(c)) shelf.get(c).items.select(w =>
      Set("published", "candidate").contains(workState.get(w))) else List()))
  val badgesNeedAllThree = works.forall(w => ids.forall(c =>
    related.get(w).contains(c) == includes(views.get(c), w)))
  val contextUsesOnlyFilteredOrder = command.op != "context" or {
    val shown = views.get(command.collection)
    if (not(includes(shown, command.work))) context == List()
    else shown.indices().exists(i => shown.nth(i) == command.work
      and context.length() == 4 and context.nth(0) == i + 1 and context.nth(1) == shown.length()
      and context.nth(2) == (if (i > 0) shown.nth(i - 1) else 0)
      and context.nth(3) == (if (i + 1 < shown.length()) shown.nth(i + 1) else 0))
  }
  val servedIsReadableNow = page.length() == 0 or (command.op == "page"
    and members(page).forall(w => includes(views.get(command.collection), w)))
  val collectionChangesKeepWorks = command.op == "work" or workState == previousWorks
  val externalWorkChangesKeepMembership = command.op != "work" or shelf == before
  val onlyOwnerWrites = shelf == before or command.actor == owner
  val ownUniqueMembership = ids.forall(c => members(shelf.get(c).items).forall(w => author(w) == owner)
    and shelf.get(c).items.length() == members(shelf.get(c).items).size())
  val reorderIsPermutation = outcome != "reordered" or {
    val current = shelf.get(command.collection)
    val prior = before.get(command.collection)
    members(current.items) == members(prior.items) and current.orderVersion == prior.orderVersion + 1
      and current.items == command.order
  }
  val staleReorderWritesNothing = outcome != "order_conflict" or shelf == before
  val staleMetadataWritesNothing = outcome != "metadata_conflict" or shelf == before
  val editKeepsAudience = outcome != "edited" or
    shelf.get(command.collection).audience == before.get(command.collection).audience
  val editRequiresMatchedFence = (command.op != "edit" or outcome != "edited") or
    (command.number == before.get(command.collection).version
      and command.value == before.get(command.collection).audience)
  val membershipDoesNotChangeMetadata = Set("added", "removed", "reordered").contains(outcome).implies({
    val c = shelf.get(command.collection)
    val prior = before.get(command.collection)
    c.version == prior.version and c.metadata == prior.metadata and c.audience == prior.audience
  })
  val collectionsSafe = closedCollectionLeaksNothing and publicAudienceOnly and eligiblePublicEmptyStillOpens
    and exactOrderedProjection and badgesNeedAllThree and contextUsesOnlyFilteredOrder and servedIsReadableNow
    and collectionChangesKeepWorks and externalWorkChangesKeepMembership and onlyOwnerWrites
    and ownUniqueMembership and reorderIsPermutation and staleReorderWritesNothing
    and staleMetadataWritesNothing and editKeepsAudience and editRequiresMatchedFence
    and membershipDoesNotChangeMetadata
}
