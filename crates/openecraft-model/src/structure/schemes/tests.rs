use super::*;
use crate::model::Project;

#[test]
fn an_aspect_has_one_role_in_a_scheme() {
    let mut s = DeviceScheme::default();
    s.set(Aspect::Location, Naming::Describing);
    s.set(Aspect::Location, Naming::Unavailable);
    assert_eq!((s.describing.len(), s.naming(Aspect::Location)), (0, Naming::Unavailable));
    s.set(Aspect::Location, Naming::Identifying);
    assert!(s.is_default());
}

#[test]
fn schemes_are_kept_in_the_file_and_a_project_without_them_writes_none() {
    let mut prj = Project::default();
    assert!(!prj.to_json().contains("device_schemes"));
    let mut s = DeviceScheme::default();
    s.set(Aspect::Location, Naming::Describing);
    prj.structures.device_schemes.insert(DeviceKind::Cable, s);
    let read = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(read.structures.device_schemes, prj.structures.device_schemes);
    assert_eq!(read.structures.identity(DeviceKind::Cable, "=A1+C1-W1"), "=A1-W1");
    assert_eq!(read.structures.identity(DeviceKind::General, "=A1+C1-W1"), "=A1+C1-W1");
}
