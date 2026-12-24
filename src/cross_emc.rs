// 无尽贪婪(avaritia)物品的 EMC 值：按原版材料成本折算，供等价交换的转换桌/凝聚器对接。
// 中子态素链由收集器凭空产出，不给默认价，避免挂机刷 EMC；可用 /emc setemc 手动定价。
pub static CROSS_EMC: &[(&str, &str, i64)] = &[
    ("avaritia:block_crystal_matrix", "水晶矩阵", 3981312),
    ("avaritia:crystal_matrix_ingot", "水晶矩阵锭", 442368),
    ("avaritia:diamond_lattice", "钻石晶格", 40960),
    ("avaritia:singularity_diamond", "奇点-钻石", 22118400),
    ("avaritia:singularity_emerald", "奇点-绿宝石", 29491200),
    ("avaritia:singularity_gold", "奇点-金", 3686400),
    ("avaritia:singularity_iron", "奇点-铁", 921600),
    ("avaritia:singularity_lapis", "奇点-青金石", 3110400),
    ("avaritia:singularity_quartz", "奇点-下界石英", 204800),
    ("avaritia:singularity_redstone", "奇点-红石", 288000),
];
