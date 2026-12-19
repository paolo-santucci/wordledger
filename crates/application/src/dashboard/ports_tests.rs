use super::DashboardReads;

#[test]
fn the_dashboard_port_is_object_safe() {
    fn reads(_: &dyn DashboardReads) {}
    let _ = reads;
}
