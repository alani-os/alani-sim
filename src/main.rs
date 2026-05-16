fn main() {
    let info = alani_sim::component_info();
    let catalog = alani_sim::sim_catalog();

    println!(
        "{} {} {:?}: {} modules, feature mask 0x{:x}",
        info.repository, info.version, info.status, catalog.module_count, catalog.features
    );
}
