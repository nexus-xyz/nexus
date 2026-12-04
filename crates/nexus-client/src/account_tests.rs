use super::*;

#[test]
fn paths_name_each_route_once_and_encode_segments() {
    assert_eq!(TENANT, "/v1/tenants/me");
    assert_eq!(ORGS, "/v1/orgs");
    assert_eq!(SWITCH_ORG, "/v1/orgs/switch");
    assert_eq!(LOGOUT, "/v1/auth/logout");
    assert_eq!(TOKENS, "/v1/auth/tokens");
    assert_eq!(MODULES, "/v1/modules");
    assert_eq!(REFERRALS, "/v1/referrals");
    assert_eq!(CLOUD_ACCOUNT, "/v1/cloud/account");
    assert_eq!(MEMBERS, "/v1/orgs/members");
    assert_eq!(DOMAINS, "/v1/orgs/domains");
    assert_eq!(INVITATIONS, "/v1/orgs/invitations");
    assert_eq!(OWNER, "/v1/orgs/owner");
    assert_eq!(ORG_BUDGET, "/v1/orgs/budget");
    assert_eq!(token("tok 1'"), "/v1/auth/tokens/tok%201'");
    assert_eq!(referrals_after("a b/c"), "/v1/referrals?cursor=a%20b%2Fc");
    assert_eq!(member_role("user_1/x"), "/v1/orgs/members/user_1%2Fx/role");
    assert_eq!(member("u'1"), "/v1/orgs/members/u%271");
    assert_eq!(domain("d 1"), "/v1/orgs/domains/d%201");
}
