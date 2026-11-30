// M2: one collection owner, three owned works + one foreign work, two collections,
// and public readers (including the owner on the public path). Each action is one commit.
module collections {
  pure val owner = 1
  pure val ids = Set(1, 2)
  pure val works = Set(1, 2, 3, 4)
  pure def author(w: int): int = if (w == 4) 2 else owner
  pure val workStates = Set("private", "pending", "published", "candidate", "hidden", "withdrawn", "deleted")

  pure def includes(items: List[int], w: int): bool = items.select(x => x == w).length() > 0
  pure def members(items: List[int]): Set[int] = works.filter(w => includes(items, w))

  type Collection = {
    life: str, items: List[int], orderVersion: int, metadata: int, version: int,
    audience: str, generation: int, review: str, attempt: int, policy: int,
    approvedVersion: int,
  }
  pure val missing: Collection = {
    life: "missing", items: List(), orderVersion: 1, metadata: 1, version: 1,
    audience: "private", generation: 0, review: "idle", attempt: 0, policy: 0, approvedVersion: 0,
  }
  type Ticket = { target: int, version: int, generation: int, policy: int }
  type Command = {
    op: str, actor: int, collection: int, work: int, value: str, number: int, order: List[int],
  }
  pure def cmd(op: str, who: int, c: int, w: int, s: str, n: int, order: List[int]): Command =
    { op: op, actor: who, collection: c, work: w, value: s, number: n, order: order }
  pure def actionFor(op: str, who: int, c: int): Command = cmd(op, who, c, 0, "", 0, List())
  pure def work(w: int, state: str): Command = cmd("work", author(w), 0, w, state, 0, List())
  pure def memberAction(op: str, who: int, c: int, w: int): Command = cmd(op, who, c, w, "", 0, List())
  pure def edit(c: int, expected: int, metadata: int): Command =
    cmd("edit", owner, c, metadata, "", expected, List())
  pure def request(c: int, version: int, ticket: int): Command =
    cmd("request", owner, c, ticket, "", version, List())
  pure def resolve(c: int, ticket: int, result: str, who: int): Command =
    cmd("resolve", who, c, ticket, result, 0, List())
  pure def reorder(c: int, version: int, order: List[int]): Command =
    cmd("reorder", owner, c, 0, "", version, order)
  pure def read(c: int, anchor: int, previousProjection: List[int]): Command =
    cmd("page", 0, c, anchor, "", 0, previousProjection)

  var shelf: int -> Collection
  var workState: int -> str
  var tickets: int -> Ticket
  var active: bool
  var policy: int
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
  pure def available(c: Collection, live: bool, currentPolicy: int, mode: str): bool =
    live and c.life == "live" and c.audience == "public" and c.policy == currentPolicy
      and (c.review == "approved" or mode == "pending")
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
    shelf' = ids.mapBy(_ => missing), workState' = works.mapBy(_ => "private"), tickets' = Map(),
    active' = true, policy' = 1, views' = ids.mapBy(_ => List()), opened' = Set(),
    related' = works.mapBy(_ => Set()), page' = List(), context' = List(),
    command' = actionFor("init", 0, 0), outcome' = "init", cursor' = 0,
    before' = ids.mapBy(_ => missing), previousWorks' = works.mapBy(_ => "private"),
  }

  action commit(c: Command, result: str, sh: int -> Collection, ps: int -> str, jobs: int -> Ticket,
      live: bool, currentPolicy: int, returned: List[int], navigation: List[int], mode: str): bool = {
    val open = ids.filter(i => available(sh.get(i), live, currentPolicy, mode))
    val projected = ids.mapBy(i => listed(sh.get(i), ps, open.contains(i), mode))
    all {
      shelf' = sh, workState' = ps, tickets' = jobs, active' = live, policy' = currentPolicy,
      views' = projected, opened' = open,
      related' = works.mapBy(w => ids.filter(i => includes(projected.get(i), w))),
      page' = returned, context' = navigation, command' = c, outcome' = result,
      cursor' = cursor + 1, before' = shelf, previousWorks' = workState,
    }
  }
  action update(c: Command, result: str, changed: Collection, jobs: int -> Ticket, mode: str): bool =
    commit(c, result, shelf.set(c.collection, changed), workState, jobs, active, policy, List(), List(), mode)
  action keep(c: Command, result: str, mode: str): bool =
    commit(c, result, shelf, workState, tickets, active, policy, List(), List(), mode)

  action dispatchWith(c: Command, mode: str): bool = {
    val target = if (ids.contains(c.collection)) shelf.get(c.collection) else missing
    val open = available(target, active, policy, mode)
    val visible = listed(target, workState, open, mode)
    val mine = c.actor == owner and active and target.life == "live"
    if (c.op == "work")
      if (workState.get(c.work) == "deleted") keep(c, "work_unavailable", mode)
      else commit(c, "work_changed", shelf, workState.set(c.work, c.value), tickets, active, policy, List(), List(), mode)
    else if (c.op == "retire")
      commit(c, "retired", shelf, workState, tickets, false, policy, List(), List(), mode)
    else if (c.op == "policy")
      commit(c, "policy_changed", shelf, workState, tickets, active, policy + 1, List(), List(), mode)
    else if (c.op == "create")
      if (c.actor != owner or not(active)) keep(c, "not_found", mode)
      else if (target.life != "missing") keep(c, "already_exists", mode)
      else update(c, "created", missing.with("life", "live"), tickets, mode)
    else if (c.op == "page")
      if (not(open)) keep(c, "not_found", mode)
      else if (c.work != 0 and (c.order != visible or not(includes(visible, c.work))))
        keep(c, "cursor_invalid", mode)
      else {
        val anchors = visible.indices().filter(i => visible.nth(i) == c.work)
        val start = if (c.work == 0) 0 else anchors.fold(0, (_, i) => i + 1)
        val result = if (start < visible.length()) List(visible.nth(start)) else List()
        commit(c, if (result == List()) "end" else "page", shelf, workState, tickets, active, policy,
          result, List(), mode)
      }
    else if (c.op == "context")
      commit(c, "context", shelf, workState, tickets, active, policy, List(), adjacent(visible, c.work), mode)
    else if (c.op == "resolve")
      if (c.actor != 0 or not(active) or target.life != "live" or target.audience != "public"
          or not(tickets.keys().contains(c.work))) keep(c, "stale_review", mode)
      else {
        val t = tickets.get(c.work)
        val matches = t.target == c.collection and t.version == target.version and t.generation == target.generation
          and t.policy == policy and c.work == target.attempt
        if (not(matches) and mode != "stale") keep(c, "stale_review", mode)
        else if (target.review == c.value) keep(c, "unchanged", mode)
        else if (target.review != "pending") keep(c, "stale_review", mode)
        else update(c, c.value, { ...target, review: c.value,
          approvedVersion: if (c.value == "approved") t.version else 0 }, tickets, mode)
      }
    else if (not(mine)) keep(c, "not_found", mode)
    else if (c.op == "add")
      if (author(c.work) != c.actor) keep(c, "foreign_work", mode)
      else if (workState.get(c.work) == "deleted") keep(c, "work_unavailable", mode)
      else if (includes(target.items, c.work)) keep(c, "unchanged", mode)
      else update(c, "added", { ...target, items: target.items.append(c.work),
        orderVersion: target.orderVersion + 1 }, tickets, mode)
    else if (c.op == "remove")
      if (not(includes(target.items, c.work))) keep(c, "unchanged", mode)
      else update(c, "removed", { ...target, items: target.items.select(w => w != c.work),
        orderVersion: target.orderVersion + 1 }, tickets, mode)
    else if (c.op == "reorder")
      if (c.number != target.orderVersion) keep(c, "order_conflict", mode)
      else if (c.order == target.items) keep(c, "unchanged", mode)
      else if (c.order.length() != target.items.length() or members(c.order) != members(target.items))
        keep(c, "invalid_order", mode)
      else update(c, "reordered", { ...target, items: c.order, orderVersion: target.orderVersion + 1 }, tickets, mode)
    else if (c.op == "edit")
      if (c.number != target.version) keep(c, "metadata_conflict", mode)
      else if (c.work == target.metadata) keep(c, "unchanged", mode)
      else update(c, "edited", { ...target, metadata: c.work, version: target.version + 1,
        review: "idle", attempt: 0, policy: 0, approvedVersion: 0 }, tickets, mode)
    else if (c.op == "request")
      if (c.number != target.version) keep(c, "metadata_conflict", mode)
      else if (tickets.keys().contains(c.work) or
          (target.policy == policy and Set("pending", "approved").contains(target.review)))
        keep(c, "unchanged", mode)
      else {
        val t = { target: c.collection, version: target.version, generation: target.generation + 1, policy: policy }
        update(c, "requested", { ...target, audience: "public", review: "pending",
          generation: t.generation, attempt: c.work, policy: policy, approvedVersion: 0 },
          tickets.put(c.work, t), mode)
      }
    else if (c.op == "close")
      update(c, if (target.audience == "private") "unchanged" else "closed",
        { ...target, audience: "private", review: "idle", attempt: 0, policy: 0, approvedVersion: 0 }, tickets, mode)
    else
      update(c, "deleted", { ...target, life: "deleted", items: List(), audience: "private",
        review: "idle", attempt: 0, policy: 0, approvedVersion: 0 }, tickets, mode)
  }
  action dispatch(c: Command): bool = dispatchWith(c, "normal")

  action step = {
    nondet a = Set(0, 1, 2).oneOf()
    nondet c = ids.oneOf()
    nondet w = works.oneOf()
    nondet s = workStates.oneOf()
    nondet ticket = 1.to(8).oneOf()
    nondet decision = Set("approved", "rejected", "retryable").oneOf()
    val target = shelf.get(c)
    any {
      dispatch(actionFor("create", a, c)), dispatch(work(w, s)), dispatch(actionFor("close", a, c)),
      dispatch(memberAction("add", a, c, w)), dispatch(memberAction("remove", a, c, w)),
      dispatch(reorder(c, target.orderVersion, target.items.foldl(List(), (xs, x) => List(x).concat(xs)))),
      dispatch(reorder(c, target.orderVersion - 1, List(w))), dispatch(edit(c, target.version, w)),
      dispatch(request(c, target.version, ticket)), dispatch(resolve(c, ticket, decision, a)),
      dispatch(read(c, w, views.get(c))), dispatch(read(c, 0, List())),
      dispatch(memberAction("context", 0, c, w)), dispatch(actionFor("delete", a, c)),
      dispatch(actionFor("retire", 0, 0)), dispatch(actionFor("policy", 0, 0)),
    }
  }

  pure val privacyScenario = List(
    actionFor("create", 2, 1), actionFor("create", 1, 1), read(2, 0, List()),
    memberAction("add", 1, 1, 1), memberAction("add", 1, 1, 2), memberAction("add", 1, 1, 3),
    memberAction("add", 1, 1, 3), memberAction("add", 1, 1, 4), memberAction("remove", 2, 1, 1),
    read(1, 0, List()), work(1, "published"), read(1, 0, List()),
    request(1, 1, 1), read(1, 0, List()), resolve(1, 1, "approved", 1), resolve(1, 1, "approved", 0),
    read(1, 0, List()), work(1, "candidate"), read(1, 0, List()), work(3, "published"),
    memberAction("context", 0, 1, 1), memberAction("context", 0, 1, 2),
    reorder(1, 4, List(3, 2, 1)), reorder(1, 4, List(1, 2, 3)),
    reorder(1, 5, List(1, 1, 3)), memberAction("context", 0, 1, 1), read(1, 3, List(1, 3)), read(1, 3, List(3, 1)),
    work(3, "withdrawn"), read(1, 3, List(3, 1)), work(1, "hidden"), read(1, 0, List()),
    actionFor("create", 1, 2), memberAction("add", 1, 2, 1), request(2, 1, 2),
    resolve(2, 2, "approved", 0), work(1, "published"), memberAction("context", 0, 2, 1),
    memberAction("remove", 1, 1, 1), work(1, "deleted"), memberAction("add", 1, 1, 1),
    read(2, 0, List()), actionFor("delete", 1, 1), read(1, 0, List()),
  )
  pure val reviewScenario = List(
    actionFor("create", 1, 1), actionFor("create", 1, 2), request(1, 1, 1),
    resolve(2, 1, "approved", 0), resolve(1, 1, "approved", 0), resolve(1, 1, "approved", 0),
    edit(1, 1, 2), edit(1, 1, 3), read(1, 0, List()), request(1, 2, 2),
    resolve(1, 1, "approved", 0), resolve(1, 2, "rejected", 0), read(1, 0, List()),
    request(1, 2, 3), resolve(1, 3, "retryable", 0), request(1, 2, 4),
    actionFor("close", 1, 1), resolve(1, 4, "approved", 0), request(1, 2, 5),
    actionFor("policy", 0, 0), resolve(1, 5, "approved", 0), request(1, 2, 6),
    resolve(1, 6, "approved", 0), request(2, 1, 7), actionFor("delete", 1, 2),
    resolve(2, 7, "approved", 0), actionFor("create", 1, 2), actionFor("retire", 0, 0),
    read(1, 0, List()), edit(1, 2, 3), resolve(1, 6, "approved", 0),
  )
  action privacyStep = all { cursor < privacyScenario.length(), dispatch(privacyScenario.nth(cursor)) }
  action reviewStep = all { cursor < reviewScenario.length(), dispatch(reviewScenario.nth(cursor)) }

  pure val orLeak = List(actionFor("create", 1, 1), memberAction("add", 1, 1, 1), work(1, "published"))
  pure val pendingLeak = List(actionFor("create", 1, 1), request(1, 1, 1))
  pure val staleLeak = List(actionFor("create", 1, 1), request(1, 1, 1), edit(1, 1, 2),
    request(1, 2, 2), resolve(1, 1, "approved", 0))
  action mutatedOrStep = all {
    cursor < orLeak.length(), dispatchWith(orLeak.nth(cursor), "or")
  }
  action mutatedPendingStep = all {
    cursor < pendingLeak.length(), dispatchWith(pendingLeak.nth(cursor), "pending")
  }
  action mutatedStaleStep = all {
    cursor < staleLeak.length(), dispatchWith(staleLeak.nth(cursor), "stale")
  }

  def mayRead(c: int): bool = {
    val x = shelf.get(c)
    active and x.life == "live" and x.audience == "public" and x.review == "approved"
      and x.policy == policy and x.approvedVersion == x.version
  }
  val closedCollectionLeaksNothing = ids.forall(c => mayRead(c) or
    (views.get(c) == List() and works.forall(w => not(related.get(w).contains(c)))))
  val approvedMetadataOnly = opened.forall(c => mayRead(c))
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
  val onlyOwnerWrites = shelf == before or command.actor == owner or (command.op == "resolve" and command.actor == 0 and active)
  val ownUniqueMembership = ids.forall(c => members(shelf.get(c).items).forall(w => author(w) == owner)
    and shelf.get(c).items.length() == members(shelf.get(c).items).size())
  val reorderIsPermutation = outcome != "reordered" or {
    val current = shelf.get(command.collection)
    val prior = before.get(command.collection)
    members(current.items) == members(prior.items) and current.orderVersion == prior.orderVersion + 1
      and current.items == command.order
  }
  val staleReorderWritesNothing = outcome != "order_conflict" or shelf == before
  val membershipDoesNotReview = Set("added", "removed", "reordered").contains(outcome).implies({
    val c = shelf.get(command.collection)
    val prior = before.get(command.collection)
    c.version == prior.version and c.generation == prior.generation and c.review == prior.review
  })
  val collectionsSafe = closedCollectionLeaksNothing and approvedMetadataOnly and eligiblePublicEmptyStillOpens
    and exactOrderedProjection and badgesNeedAllThree and contextUsesOnlyFilteredOrder and servedIsReadableNow
    and collectionChangesKeepWorks and externalWorkChangesKeepMembership and onlyOwnerWrites
    and ownUniqueMembership and reorderIsPermutation and staleReorderWritesNothing and membershipDoesNotReview
}
