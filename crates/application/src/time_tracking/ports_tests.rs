use super::TimeTx;

#[test]
fn the_time_port_is_object_safe() {
    fn store(_: &mut dyn TimeTx) {}
    let _ = store;
}
