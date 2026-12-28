-- One source snapshot. Preserve each terminal fence and both known lifetime credit machines.
-- A missed ON/OFF or threshold across unknown readability cannot be inferred from current facts.
WITH source AS MATERIALIZED (
    SELECT s.*,
           w.work_retired AND (s.component = 'impact' OR NOT w.work_thread_readable) AS work_terminal,
           NOT s.deleted AND s.valid AND s.maturity <= $1
             AND (CASE WHEN s.component = 'impact' THEN w.work_public ELSE w.work_thread_readable END) AS effective
      FROM reputation_recovery_source s
      JOIN reputation_eligible_recipients r ON r.principal_id = s.recipient_id
      JOIN reputation_live_work_facts w USING (work_id)
), plan AS MATERIALIZED (
    SELECT coalesce(s.component,e.component) AS component, coalesce(s.actor_id,e.actor_id) AS actor_id,
           coalesce(s.target_id,e.target_id) AS target_id, coalesce(s.work_id,e.work_id) AS work_id,
           coalesce(s.recipient_id,e.recipient_id) AS recipient_id,
           coalesce(s.anchor_selected,false) AS anchor_selected, coalesce(s.anchor_order,1) AS anchor_order,
           coalesce(e.terminal,false) OR coalesce(s.work_terminal, EXISTS(
               SELECT FROM reputation_live_work_facts w WHERE w.work_id = e.work_id
                 AND w.work_retired AND (e.component = 'impact' OR NOT w.work_thread_readable)
           )) OR coalesce(s.deleted, EXISTS(SELECT FROM account_deletions d WHERE d.principal_id IN (e.actor_id,e.recipient_id))) AS terminal,
           coalesce(s.effective,false) AND NOT coalesce(e.terminal,false) AS effective,
           coalesce(e.effective,false) AS old_effective,
           CASE WHEN $6 AND coalesce(e.week_state,'unstarted')='unstarted'
                THEN CASE WHEN e.effective THEN 'burned' ELSE 'unseen' END
                ELSE coalesce(e.week_state,'unstarted') END AS week_state, e.week_pending, e.week_last,
           CASE WHEN $7 AND coalesce(e.month_state,'unstarted')='unstarted'
                THEN CASE WHEN e.effective THEN 'burned' ELSE 'unseen' END
                ELSE coalesce(e.month_state,'unstarted') END AS month_state, e.month_pending, e.month_last,
           coalesce(e.week_uncertain,false) AS old_w, coalesce(e.month_uncertain,false) AS old_m,
           coalesce(s.maturity <= $1 AND s.changed,true) AS missed,
           s.maturity BETWEEN $2 AND $1 AND (s.selected OR coalesce(e.effective,false)) AS crossed_maturity,
           coalesce(s.selected,false) OR coalesce(e.effective,false) AS had_selection
      FROM source s FULL JOIN reputation_entitlements e USING(component,actor_id,target_id)
), states AS (
    SELECT p.*,
           NOT terminal AND (old_w OR ($3 AND ($5 OR (week_state <> 'burned' AND
               (missed OR (crossed_maturity AND week_state IN ('unstarted','unseen')) OR (week_state='unstarted' AND had_selection)))))) AS wu,
           NOT terminal AND (old_m OR ($4 AND ($5 OR (month_state <> 'burned' AND
               (missed OR (crossed_maturity AND month_state IN ('unstarted','unseen')) OR (month_state='unstarted' AND had_selection)))))) AS mu
      FROM plan p
), saved AS (
    INSERT INTO reputation_entitlements AS e
        (component,actor_id,target_id,work_id,recipient_id,anchor_selected,anchor_order,terminal,effective,
         week_state,week_pending,week_last,month_state,month_pending,month_last,week_uncertain,month_uncertain)
    SELECT component,actor_id,target_id,work_id,recipient_id,anchor_selected,anchor_order,terminal,effective,
           CASE WHEN wu THEN 'burned' ELSE week_state END,CASE WHEN NOT wu THEN week_pending END,week_last,
           CASE WHEN mu THEN 'burned' ELSE month_state END,CASE WHEN NOT mu THEN month_pending END,month_last,wu,mu
      FROM states
    ON CONFLICT (component,actor_id,target_id) DO UPDATE SET
        (anchor_selected,anchor_order,terminal,effective,week_state,week_pending,month_state,month_pending,
         week_uncertain,month_uncertain) =
        (excluded.anchor_selected,excluded.anchor_order,excluded.terminal,excluded.effective,
         excluded.week_state,excluded.week_pending,excluded.month_state,excluded.month_pending,
         excluded.week_uncertain,excluded.month_uncertain)
    WHERE (e.anchor_selected,e.anchor_order,e.terminal,e.effective,e.week_state,e.week_pending,
           e.month_state,e.month_pending,e.week_uncertain,e.month_uncertain) IS DISTINCT FROM
          (excluded.anchor_selected,excluded.anchor_order,excluded.terminal,excluded.effective,
           excluded.week_state,excluded.week_pending,excluded.month_state,excluded.month_pending,
           excluded.week_uncertain,excluded.month_uncertain)
)
INSERT INTO reputation_current_log(recipient_id,component,actor_id,target_id,delta,accepted_at)
SELECT recipient_id,component,actor_id,target_id,CASE WHEN effective THEN 1 ELSE -1 END,$1
  FROM states WHERE effective <> old_effective
