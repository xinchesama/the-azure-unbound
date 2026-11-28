
NDefines.NGame.END_DATE = "1821.1.2"



NDefines.NDiplomacy.CELESTIAL_EMPIRE_REFORM_COST = -5				-- Mandate cost of enacting a new reform for the Emperor of China.	推行一项天朝改革所需要消耗的天命值。
NDefines.NDiplomacy.CELESTIAL_EMPIRE_REFORM_STABILITY_COST = 0		-- Stability cost of enacting a new reform for the Emperor of China	推行一项天朝改革所需要消耗的稳定度。
NDefines.NDiplomacy.CELESTIAL_EMPIRE_REFORM_MIN_VALUE = 0		-- Minimum value of Mandate above which new reforms can be enacted.推行一项天朝改革至少需要的天命值。


NDefines.NDiplomacy.CELESTIAL_EMPIRE_DEFAULT_INFLUENCE = 100     --	夺取天命后，天命初始值

NDefines.NDiplomacy.MAX_PEACE_COST_TRIBUTARY_STATE = 80	--强制建立朝贡关系最大战争分数花费

NDefines.NDiplomacy.CELESTIAL_EMPIRE_MANDATE_PER_STABILITY = 0.24	-- Yearly change of Mandate for each point of positive stability	每点正稳定每年带来的天命增长
NDefines.NDiplomacy.CELESTIAL_EMPIRE_MANDATE_PER_STATE_WITH_PROSPERITY = 0.03	-- Yearly change of Mandate for each State with prosperity.	每个繁荣的直属州每年带来的天命增长
NDefines.NDiplomacy.CELESTIAL_EMPIRE_MANDATE_PER_HUNDRED_DEVASTATION = -10.0	-- Yearly change of Mandate for each hundred devastated development (scaled to devastation).此数值与存在荒废省份的发展度的乘积为年度天命减少（随着荒废度等比例变化）
NDefines.NDiplomacy.CELESTIAL_EMPIRE_MANDATE_PER_HUNDRED_TRIBUTARY_DEV = 0.15	-- Yearly change of Mandate for each hundred development tributary state.朝贡国每有100点发展度便可提供的年度天命增长
NDefines.NDiplomacy.CELESTIAL_EMPIRE_MANDATE_PER_5_LOANS = -0.36	-- 每5笔贷款带来的年度天命降低


NDefines.NDiplomacy.KNOWLEDGE_SHARING_INSTITUTION_GROWTH_MONTHLY = 0.1    	-- 思潮分享月度增长-#思潮分享会使首都每月+1进度，改为0.01
NDefines.NDiplomacy.KNOWLEDGE_SHARING_DURATION_YEARS = 10   	-- 思潮分享年限 #思潮分享持续时间为10年，改为50年
NDefines.NDiplomacy.KNOWLEDGE_SHARING_COST_PERCENT_MONTHLY = 1    -- 思潮分享需支付的月度收入百分比-#每月支付10%收入，改为0.1%收入


NDefines.NEconomy.IDEA_TO_TECH = -0.0	--每个已点亮理念对对应科技花费减免
NDefines.NEconomy.STATE_MAINTENANCE_DEV_FACTOR = 0.014				--	直属州发展度维护费修正
NDefines.NEconomy.STATE_MAINTENANCE_DISTANCE_FACTOR = 0.02				--	直属州距离维护费修正
NDefines.NEconomy.STATE_MAINTENANCE_CONTINENT_FACTOR = 0.0				--	直属州非同大陆维护费修正
NDefines.NEconomy.STATE_MAINTENANCE_CULTURE_FACTOR = 0.5				--	直属州非可接受文化维护费修正
-- NDefines.NEconomy.RECENT_UPRISING_IN_MONTHS = 120				--	最近的起义持续时间（月）
-- NDefines.NEconomy.GOLD_MINE_SIZE = 40							-- Base income from gold mines每单位金矿带来的年度基础收入
-- NDefines.NEconomy.GOLD_MINE_DEPLETION_THRESHOLD = 1				-- Gold mines above production level or above can be depleted高于此发展度的金矿有几率塌陷
-- NDefines.NEconomy.GOLD_MINE_DEPLETION_CHANCE = 0.075					-- Chance of gold mine being depleted (yearly per production above threshold)	（每高于塌陷阈值1点）年度金矿塌陷概率
-- NDefines.NEconomy.GOLD_INFLATION_THRESHOLD = 0.05					-- _EDEF_GOLD_INFLATION_THRESHOLD_金矿产生通货膨胀的
-- NDefines.NEconomy.GOLD_INFLATION = 1							 -- _EDEF_GOLD_INFLATION_金矿占比收入折算通货膨胀倍数
-- NDefines.NEconomy.TREASURE_FLEET_INFLATION = 1                -- 珍宝舰队占比收入折算通货膨胀
-- NDefines.NEconomy.BASE_YEARLY_INFLATION = 0					 -- yearly inflation increase 	年度通货膨胀变化量
-- NDefines.NEconomy.INFLATION_FROM_LOAN = 0.1						-- increase per loan 每笔贷款增加的通货膨胀
-- NDefines.NEconomy.BANKRUPTCY_DURATION = 10	--破产持续时间
-- NDefines.NEconomy.BANKRUPTCY_PROVINCE_DEVASTATION_GAIN = 5  --宣布破产后，全国所有省份获得的荒废度
-- NDefines.NEconomy.MINIMUM_INTERESTS = 0.1						-- _EDEF_MINIMUM_INTERESTS_最低利率
-- NDefines.NEconomy.BASE_INTERESTS = 4.0							-- Base interests基础利率

NDefines.NAI.ACCEPTABLE_BALANCE_DEFAULT = 1 --AI wants this advantage to enter battles typically. (There are some exceptions e.g. offensives.)AI倾向于进入战斗时所需的优势程度（1.2意味着它们在战斗力1.2倍于敌方部队时会试图主动攻击）
NDefines.NAI.ACCEPTABLE_BALANCE_FRIEND_IN_COMBAT = 0.50  	-- AI在有友方军队时倾向于进入战斗所需的优势程度
NDefines.NAI.ACCEPTABLE_BALANCE_MULT_OFFENSIVE = 0.55  	-- AI在有友方军队时倾向于进入战斗所需的优势程度，除非战斗中的盟友已经补充

-- NDefines.NAI.OVERLORD_VITAL_PROVINCE_CLAIM_BIAS = 1000   --	  重大意义省份对AI的重要性
-- NDefines.NAI.PEACE_TERMS_PROVINCE_BASE_MULT = 5.0 -- AI在和平条约中割地的权重修正 1改为5
NDefines.NAI.CHARTER_COMPANY_BASE_RELUCTANCE = -5						 -- Base reluctance to giving away provinces in charter company diplo action #AI卖地的基础不情愿度，从-50改成-5
-- NDefines.NAI.CORRUPTION_BUDGET_FRACTION = 0.1 	--AI将最多花费月收入的这一部分用于根除腐败。

-- NDefines.NCountry.FREE_IDEA_GROUP_COST = 0	--解锁国家理念需要的理念组数目
NDefines.NCountry.COUNTRY_DEVELOPMENT_SCALE = 2000    -- 草原游牧政体因发展度而损失游牧团结的发展度上限 country_development = { #总发展度
NDefines.NCountry.BASE_POWER_INCREASE = 0    -- 基础点数增长
NDefines.NCountry.CORE_LOSE = 50 								-- how many years until a core is lost.核心持续时间
NDefines.NCountry.CORE_LOSE_CULTURE_GROUP = 150					-- how many years until a core in a country's culture group is lost.核心对应文化与省份文化在同一文化组时的持续时间
-- NDefines.NCountry.YEARS_OF_NATIONALISM = 30 						-- _CDEF_YEARS_OF_NATIONALISM_; Years of Nationalism分离主义持续时间
-- NDefines.NCountry.CORRUPTION_COST = 0.05
-- NDefines.NCountry.ABANDON_CORE_PRESTIGE = -10.0	--放弃未争夺核心损失威望

-- NDefines.NCountry.PS_ADVANCE_TECH = 300	--提升科技点数花费

--NDefines.NDiplomacy.TRUCE_YEARS = 5 								-- _DDEF_TRUCE_YEARS_; Years of Truce停战协定时间。
--NDefines.NDiplomacy.SCALED_TRUCE_YEARS = 15						-- Additional years of truce based on % of warscore taken in war (100% warscore = full scaled truce years)停战协定年份，按照战争分数花费等比例地延长（100%战争分数时为全额停战时间）。
NDefines.NDiplomacy.REVANCHISM_MONTHLY_DECAY = 0.166			-- about 20 years to decay all of it.	复仇主义消退速度修正，默认值为20年左右完全消退。

NDefines.NReligion.MIN_HARMONIZE_DEVELOPMENT = 0   	-- 和谐宗教需要的最低发展度
NDefines.NReligion.STARTING_HARMONY = 50.0							-- Confucian countries start with this.儒教国家初始和谐度
NDefines.NReligion.YEARLY_HARMONY_INCREASE = 0.25                           	-- 年度和谐度损失
NDefines.NReligion.HARMONY_LOSS_PER_DEV_CONVERTED = -1.0              --儒教传教	每改变拥有一点发展度所损失的和谐度
NDefines.NReligion.YEARLY_HARMONY_INCREASE_WHEN_HARMONIZING = -3.25          -- 融合宗教时每年损失的和谐度

-- NDefines.NAI.CORRUPTION_BUDGET_FRACTION = 0.1 	--AI将最多花费月收入的这一部分用于根除腐败。
--NDefines.NEconomy.LAND_MAINTENANCE_FACTOR = 0.25	--陆军维护费系数

NDefines.NMilitary.BASE_MP_TO_MANPOWER = 0		-- 	每点基础人力对应人力增加
NDefines.NMilitary.SIEGE_ATTRITION = 1	--围攻损耗
-- NDefines.NMilitary.SIEGE_FORCE_NEEDED_MULTIPLIER = 3	--围攻进度增长，需要超过守军规模此倍数
-- NDefines.NMilitary.GARRISON_SIZE = 1000	--每等级守军规模
NDefines.NMilitary.FORT_DEVASTATION_IMPACT = -1.2	--10--（相邻省份最高等级）要塞年度荒废消退
NDefines.NMilitary.CONTROL_DEVASTATION_IMPACT = -1.2	--控制领土荒废度衰退
-- NDefines.NMilitary.LOOTED_DAYS = 1825	--从劫掠中恢复时间
-- NDefines.NMilitary.LOOT_DEVASTATION_IMPACT = 20	--彻底劫掠一省份带来的荒废度
-- NDefines.NMilitary.LOOTED_MAX = 100	--省份单次劫掠最大值
-- NDefines.NMilitary.LOOTED_SCALE = 2	--劫掠规模
-- NDefines.NMilitary.LOOTED_RECOVERY = 0.02	--劫掠恢复速度
-- NDefines.NMilitary.INF_LOOT = 0.25	--一支整编步兵每月劫掠的金币
-- NDefines.NMilitary.CAV_LOOT = 1	--一支整编骑兵每月劫掠的金币
-- NDefines.NMilitary.ART_LOOT = 0.1	--一支整编炮兵每月劫掠的金币
NDefines.NMilitary.MONTHLY_REINFORCE = 0.05	--补员速度
NDefines.NMilitary.EXTRA_LAND_REINFORCE_COST = 1	--补员额外花费乘数

-- NDefines.NMilitary.LAND_FORCELIMIT_EXTRA_COST_FACTOR = 1	--超出陆军上限的部队的维护费乘数
-- NDefines.NMilitary.NAVAL_FORCELIMIT_EXTRA_COST_FACTOR = 1  --超出海军上限的部队的维护费乘数

NDefines.NMilitary.INFANTRY_SPEED = 0.35	--步兵移动速度
NDefines.NMilitary.CAVALRY_SPEED = 0.35	--骑兵移动速度
NDefines.NMilitary.ARTILLERY_SPEED = 0.35	--炮兵移动速度
-- INFANTRY_SPEED	0.7	步兵移动速度
-- CAVALRY_SPEED	0.7	骑兵移动速度
-- ARTILLERY_SPEED	0.7	炮兵移动速度

-- NDefines.NMilitary.MAX_MANPOWER = 15	--恢复至最大人力所需时间
NDefines.NMilitary.MIN_MONTHLY_MANPOWER = 0	--人力恢复速度不能低于每月0人
NDefines.NCountry.ADVISOR_CUT_OFF_AGE = 15	--顾问最低年龄
--NDefines.NCountry.MAXIMUM_ADVISOR_SKILL = 10  	--顾问通过提升，最高可以达到的等级
--NDefines.NCountry.PROMOTE_COST_MONTHS_ADVISOR_SALARY = 60.0  	--提升顾问等级的月薪倍数
NDefines.NEconomy.ADVISOR_COST = 0.5	--顾问花费修正
--NDefines.NAI.PROMOTE_ADVISOR_BASE_AI_DESIRE = 30	--AI晋升顾问的权重，乘以预算/成本
NDefines.NAI.ADVISOR_BUDGET_FRACTION_MAX = 0.50	--AI最多会将月收入的这一部分花在顾问的维护上
NDefines.NAI.ADVISOR_BUDGET_FRACTION_MIN = 0.20	--AI最少会将月收入的这一部分花在顾问的维护上
-- NDefines.NAI.ADVISOR_BUDGET_FRACTION_MERITOCRACY_MAX = 0.75	--如果AI启用了择优录取制度，AI最多会将月收入的这一部分花在顾问的维护上
-- NDefines.NAI.ADVISOR_BUDGET_FRACTION_MERITOCRACY_MIN = 0.25	--如果AI启用了择优录取制度，AI最少会将月收入的这一部分花在顾问的维护上
NDefines.NAI.STATE_MAINTENANCE_BUDGET_FRACTION = 0.50	--AI将最多花费月收入的这一部分来支付直属州维护费。
-- NDefines.NAI.ARMY_BUDGET_FRACTION = 0.4	--AI将把月收入的最多这一部分用于军队的维护（基于战时费用）
-- NDefines.NAI.NAVY_BUDGET_FRACTION = 0.3	--AI将把月收入的最多这一部分用于海军的维护（根据战时费用）。
-- NDefines.NAI.FORT_BUDGET_FRACTION = 0.4	--AI将在堡垒上最多花费月收入的这一部分。
-- NDefines.NAI.CORRUPTION_BUDGET_FRACTION = 0.25	--	AI将最多花费月收入的这一部分用于根除腐败。
-- NDefines.NCountry.LOW_ARMY_PROFESSIONALISM_MIN_RANGE =	0.0	   --低陆军职业度下限节点
-- NDefines.NCountry.LOW_ARMY_PROFESSIONALISM_MAX_RANGE =	0.5	   --低陆军职业度上限节点
-- NDefines.NCountry.HIGH_ARMY_PROFESSIONALISM_MIN_RANGE =	0.5	   --高陆军职业度下限节点
-- NDefines.NCountry.HIGH_ARMY_PROFESSIONALISM_MAX_RANGE =	1.0	   --高陆军职业度上限节点
NDefines.NCountry.UNREST_REVOLT_FACTOR = 0.5	--每点叛乱度可换算为多少（基础）叛乱进度增长几率0.5
NDefines.NCountry.UPRISING_INCREASE = 5	--每次叛乱进度增长的数值10

-- NDefines.NCountry.PS_MAKE_PROVINCE_CORE = 5	--建造核心点数花费
NDefines.NCountry.MONTHS_TO_CORE_MAXIMUM = 600	--即使计算上各种修正，造核时间不会长于此数值（月）
NDefines.NCountry.MONTHS_TO_CORE_MINIMUM = 6	--即使计算上各种修正，造核时间不会短于此数值（月）
NDefines.NCountry.MONTHS_TO_CORE = 240	--核心化省份花费时间


-- NDefines.NMilitary.MERCENARY_COMPANY_MIN_REGIMENTS = 1	--雇佣军最小规模
-- NDefines.NMilitary.MERCENARY_COMPANY_MAX_REGIMENTS = 100	--雇佣军最大规模
-- NDefines.NMilitary.MERCENARY_BASE_COST = 1	--雇佣兵基础花费

NDefines.NEconomy.COLONIAL_MAINTENANCE_FACTOR = 2.0	--殖民地省份维护费系数

-- NDefines.NMilitary.FORTRESS_COST = 0.33  	--每级堡垒维护费
-- NDefines.NAI.AI_FORT_PER_DEV_RATIO = 70	--AI大约会在每拥有该数值发展度后会修建一个要塞
NDefines.NCountry.STARTING_ARMY_SIZE = 0.5	--初始国家部队规模
NDefines.NCountry.STARTING_ARMY_SIZE_AT_WAR = 0.75	--（在战争中）初始国家部队规模
-- NDefines.NCountry.STARTING_ARMY_SIZE_REBEL_THREAT = 0.1	--叛乱规模（基于陆军上限）Percentage of rebel threat added to percentage of force limit
NDefines.NCountry.REVOLT_SIZE_DEVELOPMENT_MULTIPLIER = 0.1	--叛乱规模发展度乘数
NDefines.NCountry.REVOLT_SIZE_BASE = 2	--基础叛乱规模
-- NDefines.NCountry.REVOLT_TECH_IMPACT = 0.03  	--每一级军事科技，叛军规模增长此百分比
-- NDefines.NCountry.REVOLT_TECH_MORALE = 0.01	--每一级军事科技，叛军士气增长此百分比

NDefines.NCountry.TRIBE_STARTING_DEV = 3	--部落发展度初始值
NDefines.NCountry.MIGRATORY_TRIBE_DEVELOPMENT_PROGRESS = 0.00	--部落发展度每月增长值
NDefines.NCountry.MIGRATORY_TRIBE_DEVELOPMENT_OTHER_BONUS = 0.00

NDefines.NCountry.CONCENTRATE_DEVELOPMENT_DEVELOPMENT_DECREASE = 0.05	-- 集中发展度时，被窃取省份的发展度减少比例
--NDefines.NCountry.NEIGHBOURBONUS = -0.1	--每一级邻国科技领先科技花费减免
NDefines.NDiplomacy.MAX_WARSCORE = 100	--最大战争分数
-- NDefines.NEconomy.LAND_MAINTENANCE_FACTOR = 0.25	--陆军维护费系数
-- NDefines.NMilitary.DEFAULT_WARGOAL_TICKINGWARSCORE_BONUS = 	0.4  	--进攻方/防守方达成战争目标后，战争分数每月增长默认值
-- NDefines.NMilitary.WARGOAL_MAX_BONUS = 	25	--从完成战争目标获得的战争分数最大值
-- NDefines.NMilitary.DEFAULT_WARGOAL_WARSCORE_BONUS = 	5	--完成战争目标奖励战争分数默认值
-- NDefines.NMilitary.DEFAULT_WARGOAL_BATTLESCORE_BONUS = 	3	--赢得战争战争分数奖励默认值
-- NDefines.NMilitary.SUPERIORITY_WARGOAL_WARSCORE_THRESHOLD = 	10	--从战争中获得的战争分数超过此值后，将会达成霸权战争的战争目标
-- NDefines.NMilitary.WARSCORE_MAX_FROM_BATTLES = 	50  	--从战争中获得的战争分数最大值
NDefines.NAI.PEACE_TERMS_PROVINCE_NO_CB_MULT = 0.25	--如果一个省没有有效的cb，那么AI对它的欲望就会乘以这个值（只在吞并时使用，不适用于核心）。
NDefines.NAI.PEACE_TERMS_PROVINCE_CORE_MULT = 5.0	--AI对一个省的渴望，如果它上面有一个核心，就会乘以这个。
NDefines.NAI.PEACE_TERMS_PROVINCE_WARGOAL_MULT = 2.0	--AI对一个省的渴望，如果是战争的目标，就会乘以这个。
NDefines.NAI.PEACE_TERMS_PROVINCE_CLAIM_MULT = 2.0	--AI对一个省的欲望，如果对它有要求，就会乘以这个。
NDefines.NAI.PEACE_TERMS_PROVINCE_NOT_CULTURE_MULT = 0.75	--AI对一个省的渴望，如果不是同一种文化，就会乘以这个。
NDefines.NAI.PEACE_TERMS_PROVINCE_VASSAL_MULT = 0.75	--AI对一个省的渴望，如果会给他们的附庸而不是他们自己，就会乘以这个。
NDefines.NAI.PEACE_TERMS_PROVINCE_REAL_ADJACENT_MULT = 0.5	--AI对一个省的欲望，每拥有一个相邻的省就会乘以这个
NDefines.NAI.PEACE_TERMS_PROVINCE_NOT_ADJACENT_MULT = 0.1	--如果一个省根本不相邻，那么AI对这个省的渴望就会乘以这个（包括附庸和其他省在和平中被夺取）。
NDefines.NAI.PEACE_TERMS_PROVINCE_NO_INTEREST_MULT	 = 0	--如果一个省不在他们的征服名单上，AI对这个省的渴望就会乘以这个
NDefines.NAI.PEACE_TERMS_PROVINCE_OVEREXTENSION_MIN_MULT = 0.75	--如果一个省有99%的过度扩张，AI的欲望就会乘以这个数字（不适用于核心）。
NDefines.NAI.PEACE_TERMS_PROVINCE_OVEREXTENSION_MAX_MULT = 1.5	--如果一个省有0%的过度延伸，AI的欲望就会乘以这个（不适用于核心）。
NDefines.NAI.PEACE_TERMS_PROVINCE_ISOLATED_CAPITAL_MULT = 0.9	--如果一个省是首都的话，AI对它的渴望（拿下它的成本会更高一点）

NDefines.NAI.INVADING_MAX_AWAY_RATIO = 0.33	--AI不会派遣超过这个比例的军队去入侵，并且会把剩余的军队留在已占领地区或本国待命


NDefines.NAI.PEACE_TERMS_RELEASE_VASSAL_SAME_CULTURE_GROUP_MULT = 0	--如果他们与释放者是同一文化组（但不是同一文化），那么AI对释放者的欲望会乘以这个。
NDefines.NAI.PEACE_TERMS_RELEASE_VASSAL_SAME_CULTURE_MULT = 0	--如果他们与释放者是同一文化群体，那么AI对释放国家的渴望就会乘以这个

NDefines.NAI.GOVERNING_CAPACITY_OVER_PERCENTAGE_TOLERATED = 1	--AI最多会超过行政容量百分之多少

NDefines.NAI.PEACE_TERMS_PROVINCE_BASE_MULT = 2	--AI在和平条约中割地的权重修正
NDefines.NAI.PEACE_TERMS_TRADE_POWER_BASE_MULT = 0.50	--AI在和平条约中转移贸易力量的权重修正
NDefines.NAI.PEACE_TERMS_HUMILIATE_BASE_MULT = 0.50	--AI在和平条约中侮辱敌人的权重修正
NDefines.NAI.PEACE_TERMS_REVOKE_CORES_BASE_MULT = 0.50	--AI在和平条约中放弃核心的权重修正
NDefines.NAI.PEACE_TERMS_REVOKE_REFORM_BASE_MULT = 1.0	--AI在和平条约中归还省份的权重修正
NDefines.NAI.PEACE_TERMS_RETURN_CORES_BASE_MULT = 1.0	--AI在和平条约中归还核心的权重修正
NDefines.NAI.PEACE_TERMS_RELEASE_VASSALS_BASE_MULT = 5	--AI在和平条约中附庸国家的权重修正
NDefines.NAI.PEACE_TERMS_TRANSFER_VASSALS_BASE_MULT = 5	--AI在和平条约中转移附庸的权重修正
NDefines.NAI.PEACE_TERMS_RELEASE_ANNEXED_BASE_MULT = 2	--AI在和平条约中释放国家的权重修正
NDefines.NAI.PEACE_TERMS_ANNUL_TREATIES_BASE_MULT = 0.5	--AI在和平条约中废除条约的权重修正
NDefines.NAI.PEACE_TERMS_GOLD_BASE_MULT = 0.1	--AI在和平条约中索取金币的权重修正
NDefines.NAI.PEACE_TERMS_GIVE_UP_CLAIM = 0.0	--AI在和平条约中放弃宣称的权重修正


-- ============================================================
-- 主菜单 / 开局前视角：定位到中国 · 南京（省份 1821）
-- ------------------------------------------------------------
-- 说明：苍龙未缚地图为 6400x2560（原版 5632x2048），原版 NFrontend 的相机坐标
-- 在放大后的地图上整体偏到非洲撒哈拉一带（原版 CAMERA_LOOKAT 2958/1519
-- 在本图对应省份 1794 Central Sahara），因此这里重新定位到南京。
-- 坐标取值规则：X = 地图像素 X；Z = 地图高度(2560) - 省份贴图像素 Y，
-- 即与 map/positions.txt 中省份 1821 的 position 数值一致（5109.98 / 1673.91）。
-- 若想换成别的城市，只需把下面所有 X 换成该省 positions.txt 的 X、Z 换成其 Y。
-- ============================================================

-- 主菜单旋转中心（镜头看向的点）
NDefines.NFrontend.CAMERA_LOOKAT_X = 5110.0
NDefines.NFrontend.CAMERA_LOOKAT_Y = 0.0
NDefines.NFrontend.CAMERA_LOOKAT_Z = 1674.0

-- 设置界面旋转中心
NDefines.NFrontend.CAMERA_LOOKAT_SETTINGS_X = 5110.0
NDefines.NFrontend.CAMERA_LOOKAT_SETTINGS_Y = 0.0
NDefines.NFrontend.CAMERA_LOOKAT_SETTINGS_Z = 1674.0

-- 主菜单开场镜头起点（Y 为高度）
NDefines.NFrontend.CAMERA_START_X = 5110.0
NDefines.NFrontend.CAMERA_START_Y = 1000.0
NDefines.NFrontend.CAMERA_START_Z = 1525.0

-- 主菜单开场镜头移动终点
NDefines.NFrontend.CAMERA_END_X = 5110.0
NDefines.NFrontend.CAMERA_END_Y = 1125.0
NDefines.NFrontend.CAMERA_END_Z = 1525.0

-- 主界面（frontend）相机
NDefines.NFrontend.FRONTEND_POS_X = 5110.0
NDefines.NFrontend.FRONTEND_POS_Y = 1125.0
NDefines.NFrontend.FRONTEND_POS_Z = 1650.0
NDefines.NFrontend.FRONTEND_LOOK_X = 5110.0
NDefines.NFrontend.FRONTEND_LOOK_Y = 0.0
NDefines.NFrontend.FRONTEND_LOOK_Z = 1674.0

-- 设置界面相机
NDefines.NFrontend.SETTINGS_POS_X = 5110.0
NDefines.NFrontend.SETTINGS_POS_Y = 689.0
NDefines.NFrontend.SETTINGS_POS_Z = 998.0
NDefines.NFrontend.SETTINGS_LOOK_X = 5150.0
NDefines.NFrontend.SETTINGS_LOOK_Y = 0.0
NDefines.NFrontend.SETTINGS_LOOK_Z = 1480.0

-- 多人游戏选项界面相机
NDefines.NFrontend.MP_OPTIONS_POS_X = 5110.0
NDefines.NFrontend.MP_OPTIONS_POS_Y = 1153.0
NDefines.NFrontend.MP_OPTIONS_POS_Z = 1085.0
NDefines.NFrontend.MP_OPTIONS_LOOK_X = 5110.0
NDefines.NFrontend.MP_OPTIONS_LOOK_Y = 0.0
NDefines.NFrontend.MP_OPTIONS_LOOK_Z = 1224.0

-- 教程界面相机
NDefines.NFrontend.TUTORIAL_POS_X = 5046.0
NDefines.NFrontend.TUTORIAL_POS_Y = 155.0
NDefines.NFrontend.TUTORIAL_POS_Z = 1424.0
NDefines.NFrontend.TUTORIAL_LOOK_X = 5033.0
NDefines.NFrontend.TUTORIAL_LOOK_Y = 26.0
NDefines.NFrontend.TUTORIAL_LOOK_Z = 1604.0

-- 内容（DLC/新闻）界面相机
NDefines.NFrontend.CONTENT_POS_X = 5110.0
NDefines.NFrontend.CONTENT_POS_Y = 1153.0
NDefines.NFrontend.CONTENT_POS_Z = 1410.0
NDefines.NFrontend.CONTENT_LOOK_X = 5110.0
NDefines.NFrontend.CONTENT_LOOK_Y = 0.0
NDefines.NFrontend.CONTENT_LOOK_Z = 1674.0

-- 制作人员名单界面相机
NDefines.NFrontend.CREDITS_POS_X = 5229.0
NDefines.NFrontend.CREDITS_POS_Y = 289.0
NDefines.NFrontend.CREDITS_POS_Z = 1660.0
NDefines.NFrontend.CREDITS_LOOK_X = 5232.0
NDefines.NFrontend.CREDITS_LOOK_Y = 24.0
NDefines.NFrontend.CREDITS_LOOK_Z = 1925.0
