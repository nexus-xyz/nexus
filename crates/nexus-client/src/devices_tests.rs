use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(DEVICES, "/v1/devices");
    assert_eq!(WHOAMI, "/v1/auth/whoami");
    assert_eq!(RECOVERY_KEY, "/v1/orgs/recovery-key");
    assert_eq!(approve("dev_1"), "/v1/devices/dev_1/approve");
    assert_eq!(revoke("dev_1"), "/v1/devices/dev_1/revoke");
}
