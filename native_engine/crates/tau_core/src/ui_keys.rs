//! Compile-time `&'static str` key tables for the 5-page UI projector.
//! Generated once by `gen_ui_keys.js`; no runtime string construction.

#![allow(dead_code)]

macro_rules! good_keys {
    ($prefix:literal) => {
        [
            concat!($prefix, "food"), concat!($prefix, "daily"),
            concat!($prefix, "tool"), concat!($prefix, "clothleather"),
            concat!($prefix, "drink"), concat!($prefix, "utensil"),
            concat!($prefix, "treasure"), concat!($prefix, "spice"),
        ]
    };
}

pub const PROD: [&str; 8] = good_keys!("NE_ec_dsp_prod_");
pub const PROD_SHARE: [&str; 8] = good_keys!("NE_ec_dsp_prod_share_");
pub const DOM_REVENUE: [&str; 8] = good_keys!("NE_ec_dsp_dom_m_rev_");
pub const MIG: [&str; 3] = ["NE_ec_mig_lower", "NE_ec_mig_middle", "NE_ec_mig_upper"];

pub const DPOP: [&str; 3] = [
    "NE_ec_dpop_lower", "NE_ec_dpop_middle", "NE_ec_dpop_upper",
];

pub const SOL: [&str; 3] = [
    "NE_ec_sol_lower", "NE_ec_sol_middle", "NE_ec_sol_upper",
];

pub const TAX_RATE: [&str; 3] = [
    "NE_ec_tax_rate_lower", "NE_ec_tax_rate_middle", "NE_ec_tax_rate_upper",
];

pub const SHARE: [&str; 3] = [
    "NE_ec_dsp_share_lower", "NE_ec_dsp_share_middle", "NE_ec_dsp_share_upper",
];

pub const TRANSFER: [&str; 3] = [
    "NE_ec_dsp_m_transfer_lower", "NE_ec_dsp_m_transfer_middle", "NE_ec_dsp_m_transfer_upper",
];

pub const SPENT: [&str; 3] = [
    "NE_ec_dsp_m_spent_lower", "NE_ec_dsp_m_spent_middle", "NE_ec_dsp_m_spent_upper",
];

pub const RSUM: [&str; 3] = [
    "NE_ec_dsp_rsum_lower", "NE_ec_dsp_rsum_middle", "NE_ec_dsp_rsum_upper",
];

pub const DSUM: [&str; 3] = [
    "NE_ec_dsp_dsum_lower", "NE_ec_dsp_dsum_middle", "NE_ec_dsp_dsum_upper",
];

pub const BSUM: [&str; 3] = [
    "NE_ec_dsp_bsum_lower", "NE_ec_dsp_bsum_middle", "NE_ec_dsp_bsum_upper",
];

pub const BR: [&str; 3] = [
    "NE_ec_dsp_br_lower", "NE_ec_dsp_br_middle", "NE_ec_dsp_br_upper",
];

pub const DR: [&str; 3] = [
    "NE_ec_dsp_dr_lower", "NE_ec_dsp_dr_middle", "NE_ec_dsp_dr_upper",
];

pub const HG: [&str; 3] = [
    "NE_ec_dsp_hg_lower", "NE_ec_dsp_hg_middle", "NE_ec_dsp_hg_upper",
];

pub const SAT: [[&str; 3]; 8] = [
    ["NE_ec_sat_food_lower", "NE_ec_sat_food_middle", "NE_ec_sat_food_upper"],
    ["NE_ec_sat_daily_lower", "NE_ec_sat_daily_middle", "NE_ec_sat_daily_upper"],
    ["NE_ec_sat_tool_lower", "NE_ec_sat_tool_middle", "NE_ec_sat_tool_upper"],
    ["NE_ec_sat_clothleather_lower", "NE_ec_sat_clothleather_middle", "NE_ec_sat_clothleather_upper"],
    ["NE_ec_sat_drink_lower", "NE_ec_sat_drink_middle", "NE_ec_sat_drink_upper"],
    ["NE_ec_sat_utensil_lower", "NE_ec_sat_utensil_middle", "NE_ec_sat_utensil_upper"],
    ["NE_ec_sat_treasure_lower", "NE_ec_sat_treasure_middle", "NE_ec_sat_treasure_upper"],
    ["NE_ec_sat_spice_lower", "NE_ec_sat_spice_middle", "NE_ec_sat_spice_upper"],
];

pub const BUY: [[&str; 3]; 8] = [
    ["NE_ec_dsp_buy_food_lower", "NE_ec_dsp_buy_food_middle", "NE_ec_dsp_buy_food_upper"],
    ["NE_ec_dsp_buy_daily_lower", "NE_ec_dsp_buy_daily_middle", "NE_ec_dsp_buy_daily_upper"],
    ["NE_ec_dsp_buy_tool_lower", "NE_ec_dsp_buy_tool_middle", "NE_ec_dsp_buy_tool_upper"],
    ["NE_ec_dsp_buy_clothleather_lower", "NE_ec_dsp_buy_clothleather_middle", "NE_ec_dsp_buy_clothleather_upper"],
    ["NE_ec_dsp_buy_drink_lower", "NE_ec_dsp_buy_drink_middle", "NE_ec_dsp_buy_drink_upper"],
    ["NE_ec_dsp_buy_utensil_lower", "NE_ec_dsp_buy_utensil_middle", "NE_ec_dsp_buy_utensil_upper"],
    ["NE_ec_dsp_buy_treasure_lower", "NE_ec_dsp_buy_treasure_middle", "NE_ec_dsp_buy_treasure_upper"],
    ["NE_ec_dsp_buy_spice_lower", "NE_ec_dsp_buy_spice_middle", "NE_ec_dsp_buy_spice_upper"],
];

pub const CVAL: [[&str; 3]; 8] = [
    ["NE_ec_dsp_cval_food_lower", "NE_ec_dsp_cval_food_middle", "NE_ec_dsp_cval_food_upper"],
    ["NE_ec_dsp_cval_daily_lower", "NE_ec_dsp_cval_daily_middle", "NE_ec_dsp_cval_daily_upper"],
    ["NE_ec_dsp_cval_tool_lower", "NE_ec_dsp_cval_tool_middle", "NE_ec_dsp_cval_tool_upper"],
    ["NE_ec_dsp_cval_clothleather_lower", "NE_ec_dsp_cval_clothleather_middle", "NE_ec_dsp_cval_clothleather_upper"],
    ["NE_ec_dsp_cval_drink_lower", "NE_ec_dsp_cval_drink_middle", "NE_ec_dsp_cval_drink_upper"],
    ["NE_ec_dsp_cval_utensil_lower", "NE_ec_dsp_cval_utensil_middle", "NE_ec_dsp_cval_utensil_upper"],
    ["NE_ec_dsp_cval_treasure_lower", "NE_ec_dsp_cval_treasure_middle", "NE_ec_dsp_cval_treasure_upper"],
    ["NE_ec_dsp_cval_spice_lower", "NE_ec_dsp_cval_spice_middle", "NE_ec_dsp_cval_spice_upper"],
];

pub const DEMAND: [[&str; 8]; 3] = [
    ["NE_ec_demand_lower_food", "NE_ec_demand_lower_daily", "NE_ec_demand_lower_tool", "NE_ec_demand_lower_clothleather", "NE_ec_demand_lower_drink", "NE_ec_demand_lower_utensil", "NE_ec_demand_lower_treasure", "NE_ec_demand_lower_spice"],
    ["NE_ec_demand_middle_food", "NE_ec_demand_middle_daily", "NE_ec_demand_middle_tool", "NE_ec_demand_middle_clothleather", "NE_ec_demand_middle_drink", "NE_ec_demand_middle_utensil", "NE_ec_demand_middle_treasure", "NE_ec_demand_middle_spice"],
    ["NE_ec_demand_upper_food", "NE_ec_demand_upper_daily", "NE_ec_demand_upper_tool", "NE_ec_demand_upper_clothleather", "NE_ec_demand_upper_drink", "NE_ec_demand_upper_utensil", "NE_ec_demand_upper_treasure", "NE_ec_demand_upper_spice"],
];

pub const MARKET: [[&str; 8]; 21] = [
    ["NE_ec_dsp_stock_food", "NE_ec_dsp_stock_daily", "NE_ec_dsp_stock_tool", "NE_ec_dsp_stock_clothleather", "NE_ec_dsp_stock_drink", "NE_ec_dsp_stock_utensil", "NE_ec_dsp_stock_treasure", "NE_ec_dsp_stock_spice"],
    ["NE_ec_dsp_price_food", "NE_ec_dsp_price_daily", "NE_ec_dsp_price_tool", "NE_ec_dsp_price_clothleather", "NE_ec_dsp_price_drink", "NE_ec_dsp_price_utensil", "NE_ec_dsp_price_treasure", "NE_ec_dsp_price_spice"],
    ["NE_ec_dsp_import_food", "NE_ec_dsp_import_daily", "NE_ec_dsp_import_tool", "NE_ec_dsp_import_clothleather", "NE_ec_dsp_import_drink", "NE_ec_dsp_import_utensil", "NE_ec_dsp_import_treasure", "NE_ec_dsp_import_spice"],
    ["NE_ec_dsp_export_food", "NE_ec_dsp_export_daily", "NE_ec_dsp_export_tool", "NE_ec_dsp_export_clothleather", "NE_ec_dsp_export_drink", "NE_ec_dsp_export_utensil", "NE_ec_dsp_export_treasure", "NE_ec_dsp_export_spice"],
    ["NE_ec_dsp_open_stock_food", "NE_ec_dsp_open_stock_daily", "NE_ec_dsp_open_stock_tool", "NE_ec_dsp_open_stock_clothleather", "NE_ec_dsp_open_stock_drink", "NE_ec_dsp_open_stock_utensil", "NE_ec_dsp_open_stock_treasure", "NE_ec_dsp_open_stock_spice"],
    ["NE_ec_dsp_out_food", "NE_ec_dsp_out_daily", "NE_ec_dsp_out_tool", "NE_ec_dsp_out_clothleather", "NE_ec_dsp_out_drink", "NE_ec_dsp_out_utensil", "NE_ec_dsp_out_treasure", "NE_ec_dsp_out_spice"],
    ["NE_ec_dsp_used_food", "NE_ec_dsp_used_daily", "NE_ec_dsp_used_tool", "NE_ec_dsp_used_clothleather", "NE_ec_dsp_used_drink", "NE_ec_dsp_used_utensil", "NE_ec_dsp_used_treasure", "NE_ec_dsp_used_spice"],
    ["NE_ec_dsp_loss_food", "NE_ec_dsp_loss_daily", "NE_ec_dsp_loss_tool", "NE_ec_dsp_loss_clothleather", "NE_ec_dsp_loss_drink", "NE_ec_dsp_loss_utensil", "NE_ec_dsp_loss_treasure", "NE_ec_dsp_loss_spice"],
    ["NE_ec_dsp_spoil_food", "NE_ec_dsp_spoil_daily", "NE_ec_dsp_spoil_tool", "NE_ec_dsp_spoil_clothleather", "NE_ec_dsp_spoil_drink", "NE_ec_dsp_spoil_utensil", "NE_ec_dsp_spoil_treasure", "NE_ec_dsp_spoil_spice"],
    ["NE_ec_dsp_unit_food", "NE_ec_dsp_unit_daily", "NE_ec_dsp_unit_tool", "NE_ec_dsp_unit_clothleather", "NE_ec_dsp_unit_drink", "NE_ec_dsp_unit_utensil", "NE_ec_dsp_unit_treasure", "NE_ec_dsp_unit_spice"],
    ["NE_ec_dsp_target_price_food", "NE_ec_dsp_target_price_daily", "NE_ec_dsp_target_price_tool", "NE_ec_dsp_target_price_clothleather", "NE_ec_dsp_target_price_drink", "NE_ec_dsp_target_price_utensil", "NE_ec_dsp_target_price_treasure", "NE_ec_dsp_target_price_spice"],
    ["NE_ec_dsp_ref_food", "NE_ec_dsp_ref_daily", "NE_ec_dsp_ref_tool", "NE_ec_dsp_ref_clothleather", "NE_ec_dsp_ref_drink", "NE_ec_dsp_ref_utensil", "NE_ec_dsp_ref_treasure", "NE_ec_dsp_ref_spice"],
    ["NE_ec_dsp_avg_food", "NE_ec_dsp_avg_daily", "NE_ec_dsp_avg_tool", "NE_ec_dsp_avg_clothleather", "NE_ec_dsp_avg_drink", "NE_ec_dsp_avg_utensil", "NE_ec_dsp_avg_treasure", "NE_ec_dsp_avg_spice"],
    ["NE_ec_dsp_sratio_food", "NE_ec_dsp_sratio_daily", "NE_ec_dsp_sratio_tool", "NE_ec_dsp_sratio_clothleather", "NE_ec_dsp_sratio_drink", "NE_ec_dsp_sratio_utensil", "NE_ec_dsp_sratio_treasure", "NE_ec_dsp_sratio_spice"],
    ["NE_ec_dsp_imval_food", "NE_ec_dsp_imval_daily", "NE_ec_dsp_imval_tool", "NE_ec_dsp_imval_clothleather", "NE_ec_dsp_imval_drink", "NE_ec_dsp_imval_utensil", "NE_ec_dsp_imval_treasure", "NE_ec_dsp_imval_spice"],
    ["NE_ec_dsp_exval_food", "NE_ec_dsp_exval_daily", "NE_ec_dsp_exval_tool", "NE_ec_dsp_exval_clothleather", "NE_ec_dsp_exval_drink", "NE_ec_dsp_exval_utensil", "NE_ec_dsp_exval_treasure", "NE_ec_dsp_exval_spice"],
    ["NE_ec_dsp_stockval_food", "NE_ec_dsp_stockval_daily", "NE_ec_dsp_stockval_tool", "NE_ec_dsp_stockval_clothleather", "NE_ec_dsp_stockval_drink", "NE_ec_dsp_stockval_utensil", "NE_ec_dsp_stockval_treasure", "NE_ec_dsp_stockval_spice"],
    ["NE_ec_dsp_import_source_food", "NE_ec_dsp_import_source_daily", "NE_ec_dsp_import_source_tool", "NE_ec_dsp_import_source_clothleather", "NE_ec_dsp_import_source_drink", "NE_ec_dsp_import_source_utensil", "NE_ec_dsp_import_source_treasure", "NE_ec_dsp_import_source_spice"],
    ["NE_ec_dsp_export_dest_food", "NE_ec_dsp_export_dest_daily", "NE_ec_dsp_export_dest_tool", "NE_ec_dsp_export_dest_clothleather", "NE_ec_dsp_export_dest_drink", "NE_ec_dsp_export_dest_utensil", "NE_ec_dsp_export_dest_treasure", "NE_ec_dsp_export_dest_spice"],
    ["NE_ec_dsp_last_import_food", "NE_ec_dsp_last_import_daily", "NE_ec_dsp_last_import_tool", "NE_ec_dsp_last_import_clothleather", "NE_ec_dsp_last_import_drink", "NE_ec_dsp_last_import_utensil", "NE_ec_dsp_last_import_treasure", "NE_ec_dsp_last_import_spice"],
    ["NE_ec_dsp_last_export_food", "NE_ec_dsp_last_export_daily", "NE_ec_dsp_last_export_tool", "NE_ec_dsp_last_export_clothleather", "NE_ec_dsp_last_export_drink", "NE_ec_dsp_last_export_utensil", "NE_ec_dsp_last_export_treasure", "NE_ec_dsp_last_export_spice"],
];

pub const MER: [[&str; 8]; 3] = [
    ["NE_ec_dsp_mer_stock_food", "NE_ec_dsp_mer_stock_daily", "NE_ec_dsp_mer_stock_tool", "NE_ec_dsp_mer_stock_clothleather", "NE_ec_dsp_mer_stock_drink", "NE_ec_dsp_mer_stock_utensil", "NE_ec_dsp_mer_stock_treasure", "NE_ec_dsp_mer_stock_spice"],
    ["NE_ec_dsp_mer_buy_food", "NE_ec_dsp_mer_buy_daily", "NE_ec_dsp_mer_buy_tool", "NE_ec_dsp_mer_buy_clothleather", "NE_ec_dsp_mer_buy_drink", "NE_ec_dsp_mer_buy_utensil", "NE_ec_dsp_mer_buy_treasure", "NE_ec_dsp_mer_buy_spice"],
    ["NE_ec_dsp_mer_sell_food", "NE_ec_dsp_mer_sell_daily", "NE_ec_dsp_mer_sell_tool", "NE_ec_dsp_mer_sell_clothleather", "NE_ec_dsp_mer_sell_drink", "NE_ec_dsp_mer_sell_utensil", "NE_ec_dsp_mer_sell_treasure", "NE_ec_dsp_mer_sell_spice"],
];

pub const M_INC: [&str; 8] = [
    "NE_ec_dsp_m_inc_food", "NE_ec_dsp_m_inc_daily", "NE_ec_dsp_m_inc_tool", "NE_ec_dsp_m_inc_clothleather", "NE_ec_dsp_m_inc_drink", "NE_ec_dsp_m_inc_utensil", "NE_ec_dsp_m_inc_treasure", "NE_ec_dsp_m_inc_spice",
];

pub const M_OUT: [&str; 8] = [
    "NE_ec_dsp_out_food", "NE_ec_dsp_out_daily", "NE_ec_dsp_out_tool", "NE_ec_dsp_out_clothleather", "NE_ec_dsp_out_drink", "NE_ec_dsp_out_utensil", "NE_ec_dsp_out_treasure", "NE_ec_dsp_out_spice",
];
