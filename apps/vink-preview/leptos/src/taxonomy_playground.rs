//! Internal scratch surface. The server decides principal, revision grant and execution profile.
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;
use serde_json::{Value, json};
use vink_ui::Button;
use wasm_bindgen::prelude::*;

// The authenticated App host supplies this intent handler. The gallery owns no transport.
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name = vinkTaxonomyIntent)]
    async fn host_intent(intent: &str, revision: &str, body: &str) -> Result<JsValue, JsValue>;
}
#[derive(Clone, Deserialize)]
struct Child {
    id: String,
    label: String,
    parent: String,
    parent_label: String,
}
#[derive(Clone, Deserialize)]
struct Job {
    id: String,
    generation: i64,
    state: String,
    provenance: String,
    attempts: i32,
    reason: Option<String>,
}
#[derive(Clone, Deserialize)]
struct Snapshot {
    basis: String,
    overrides: Vec<OverrideAudit>,
    work_id: String,
    revision_id: String,
    epoch: i64,
    catalog_version: i64,
    catalog: Vec<Child>,
    roots: Vec<String>,
    shadow: Vec<String>,
    effective: Vec<String>,
    override_version: i64,
    jobs: Vec<Job>,
}
#[derive(Clone, Deserialize)]
struct OverrideAudit {
    version: i64,
    tag_id: String,
    kind: String,
    authority: String,
}
impl Snapshot {
    fn labels(&self, ids: &[String]) -> String {
        let labels = ids
            .iter()
            .map(|id| {
                self.catalog
                    .iter()
                    .find(|c| c.id == *id)
                    .map_or_else(|| id.clone(), |c| c.label.clone())
            })
            .collect::<Vec<_>>();
        if labels.is_empty() {
            "∅".into()
        } else {
            labels.join(", ")
        }
    }
}
async fn intent(action: &str, revision: &str, body: &str) -> Result<String, String> {
    host_intent(action, revision, body)
        .await
        .map_err(|e| e.as_string().unwrap_or_else(|| "Mất kết nối".into()))?
        .as_string()
        .ok_or_else(|| "Dữ liệu không hợp lệ".into())
}
async fn read<T: serde::de::DeserializeOwned>(action: &str, revision: &str) -> Result<T, String> {
    serde_json::from_str(&intent(action, revision, "").await?)
        .map_err(|_| "Dữ liệu không hợp lệ".into())
}
async fn post(action: &str, revision: &str, body: Value) -> Result<String, String> {
    intent(action, revision, &body.to_string()).await
}
#[component]
pub fn Playground() -> impl IntoView {
    let fixtures = RwSignal::new(Vec::<String>::new());
    let revision = RwSignal::new(String::new());
    let data = RwSignal::new(None::<Snapshot>);
    let status = RwSignal::new(String::new());
    let scenario = RwSignal::new("manual".to_owned());
    let selected = RwSignal::new(Vec::<String>::new());
    let tag = RwSignal::new(String::new());
    let kind = RwSignal::new("add".to_owned());
    let reason = RwSignal::new(String::new());
    let refresh = RwSignal::new(0_u64);
    spawn_local(async move {
        match read::<Vec<String>>("fixtures", "").await {
            Ok(list) => {
                if let Some(first) = list.first() {
                    revision.set(first.clone())
                } else {
                    status.set("Chưa có fixture được cấp quyền.".into())
                }
                fixtures.set(list);
            }
            Err(e) => status.set(e),
        }
    });
    Effect::new(move |_| {
        let id = revision.get();
        let version = refresh.get();
        if id.is_empty() {
            return;
        }
        spawn_local(async move {
            let res = read::<Snapshot>("snapshot", &id).await;
            if revision.get_untracked() != id || refresh.get_untracked() != version {
                return;
            }
            match res {
                Ok(s) => {
                    let pending = s.jobs.first().is_some_and(|j| {
                        matches!(j.state.as_str(), "queued" | "running" | "retry")
                    });
                    data.set(Some(s));
                    if pending {
                        set_timeout(
                            move || refresh.update(|v| *v += 1),
                            std::time::Duration::from_millis(400),
                        );
                    }
                }
                Err(e) => {
                    data.set(None);
                    status.set(e)
                }
            }
        });
    });
    let run = Callback::new(move |()| {
        let Some(snapshot) = data.get_untracked() else {
            return;
        };
        let scenario = scenario.get_untracked();
        let Some(uuid) = web_sys::window()
            .and_then(|w| w.crypto().ok())
            .map(|c| c.random_uuid())
        else {
            return;
        };
        let ids = if scenario == "manual" {
            selected.get_untracked()
        } else {
            vec![]
        };
        spawn_local(async move {
            match post(
                "run",
                &snapshot.revision_id,
                json!({"request_id":uuid,"scenario":scenario,"children":ids}),
            )
            .await
            {
                Ok(id) => status.set(format!("Đã nhận job {id}")),
                Err(e) => status.set(e),
            }
            refresh.update(|v| *v += 1);
        });
    });
    let change = Callback::new(move |()| {
        let Some(s) = data.get_untracked() else {
            return;
        };
        let body = json!({"work":s.work_id,"tag":tag.get_untracked(),"kind":kind.get_untracked(),"reason":reason.get_untracked(),"expected_version":s.override_version});
        spawn_local(async move {
            match post("override", &s.revision_id, body).await {
                Ok(_) => status.set("Đã ghi quyết định Admin.".into()),
                Err(e) => status.set(e),
            }
            refresh.update(|v| *v += 1);
        });
    });
    view! {
        <vink_ui::UiRoot preferences=vink_ui::Preferences::default()><main class="taxonomy-playground" lang="vi">
        <h1>"Playground phân loại"</h1>
        <label>"Revision công khai "<select prop:value=move ||revision.get() on:change=move|ev|{
            data.set(None);selected.set(vec![]);tag.set(String::new());revision.set(event_target_value(&ev));
        }>{move || fixtures.get().into_iter().map(|id|view!{<option value=id.clone()>{id.clone()}</option>}).collect_view()}</select></label>
        <p role="status">{move ||status.get()}</p>
        <Button on_press=Callback::new(move |()|refresh.update(|v|*v+=1))>"Đọc lại"</Button>
        {move ||data.get().map(|s|{
            let children=s.catalog.clone();
            let tags=s.catalog.clone();
            let roots=s.roots.iter().map(|id|s.catalog.iter().find(|c| &c.parent==id).map_or(id.as_str(),|c|c.parent_label.as_str())).collect::<Vec<_>>().join(", ");
            view!{
            <p>{format!("Epoch {} · Danh mục v{} · Gốc tác giả {} · {}",s.epoch,s.catalog_version,roots,s.basis)}</p>
            <section><h2>"Mô phỏng"</h2>
            <label>"Kịch bản "<select id="taxonomy-scenario" prop:value=move||scenario.get() on:change=move|ev|scenario.set(event_target_value(&ev))>
            {["manual","success","empty","unknown","six","timeout","429","late","malformed"].map(|name|view!{<option value=name>{name}</option>})}
            </select></label>
            <fieldset><legend>"Chọn tối đa 5 chủ đề con"</legend>{children.into_iter().map(|c|{
                let id=c.id.clone();let selected_id=c.id.clone();let limit_id=c.id.clone();
                view!{<label><input type="checkbox" value=c.id disabled=move||selected.with(|ids|ids.len()>=5 && !ids.contains(&limit_id)) prop:checked=move||selected.with(|ids|ids.contains(&selected_id)) on:change=move|ev|{
                    let checked=event_target_checked(&ev);
                    selected.update(|ids|{ids.retain(|v|v!=&id);if checked && ids.len()<5{ids.push(id.clone())}});
                }/>{format!("{} / {}",c.parent_label,c.label)}</label>}
            }).collect_view()}</fieldset>
            <Button id="taxonomy-run" on_press=run>"Chạy mô phỏng"</Button></section>
            <section><h2>"Kết quả đã ghi"</h2>
            <p>"Đề xuất "<output id="taxonomy-shadow">{s.labels(&s.shadow)}</output></p>
            <p>"Hiệu lực trong Preview "<output id="taxonomy-effective" data-override-version=s.override_version>{s.labels(&s.effective)}</output></p>
            <ol id="taxonomy-jobs">{s.jobs.into_iter().map(|j|view!{<li data-state=j.state.clone()>{format!("{} · {} · lượt {} · {} · {} lần thử · {}",j.id,j.provenance,j.generation,j.state,j.attempts,j.reason.unwrap_or_default())}</li>}).collect_view()}</ol></section>
            <section><h2>"Ghi đè Admin"</h2>
            <label>"Chủ đề "<select id="taxonomy-tag" prop:value=move||tag.get() on:change=move|ev|tag.set(event_target_value(&ev))><option value="">"Chọn chủ đề"</option>{tags.into_iter().map(|c|view!{<option value=c.id>{format!("{} / {}",c.parent_label,c.label)}</option>}).collect_view()}</select></label>
            <label>"Thao tác "<select id="taxonomy-action" prop:value=move||kind.get() on:change=move|ev|kind.set(event_target_value(&ev))>
            <option value="add">"Thêm"</option><option value="exclude">"Loại"</option><option value="clear">"Bỏ ghi đè"</option></select></label>
            <label>"Lý do "<input id="taxonomy-reason" maxlength="200" prop:value=move||reason.get() on:input=move|ev|reason.set(event_target_value(&ev))/></label>
            <Button id="taxonomy-override" on_press=change>"Ghi quyết định"</Button>
            <ol>{s.overrides.into_iter().map(|o|view!{<li>{format!("v{} · {} · {} · {}",o.version,o.kind,o.tag_id,o.authority)}</li>}).collect_view()}</ol></section>
            }
        })}
        </main></vink_ui::UiRoot>
    }
}
