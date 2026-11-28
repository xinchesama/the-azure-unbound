NDefines.NGame.MAX_FEDERATION_COUNTRIES = 100			-- Max is 100
--NDefines.NDiplomacy.DESIRED_NUM_OF_ELECTORS = 4  --维持神圣罗马帝国帝国威望所需选帝侯最小值。
NDefines.NCountry.TRIBE_MIGRATION_NON_TRIBAL_LAND_COOLDOWN_YEARS = 5	---迁徙部落迁徙冷却期
NDefines.NCountry.TRIBE_SETTLE_ADM_COST = 500	---迁徙部落定居所需消耗的行政点
NDefines.NCountry.TRIBE_SETTLE_DIP_COST = 500	---迁徙部落定居所需消耗的外交点
NDefines.NCountry.TRIBE_SETTLE_MIL_COST = 500	---迁徙部落定居所需消耗的军事点
-- NDefines.NCountry.TRIBE_MIGRATION_ADM_COST = 9999	---迁徙部落迁徙所需要消耗的行政点
-- NDefines.NCountry.TRIBE_MIGRATION_DIP_COST = 9999	---迁徙部落迁徙所需要消耗的外交点
-- NDefines.NCountry.TRIBE_MIGRATION_MIL_COST = 9999	---迁徙部落迁徙所需要消耗的军事点
NDefines.NCountry.FEDERATION_ADVANCEMENT_COHESION_REQUIREMENT = 100	--部落革新所需要的部落凝聚力
NDefines.NCountry.FEDERATION_ADVANCEMENT_COHESION_COST = 100	--部落革新所需要消耗的部落凝聚力

NDefines.NCountry.COHESION_FEDERATION_MEMBER_WRONG_CULTURE = 0.05	--同一文化组不同文化的部落成员所提供的部落凝聚力
NDefines.NCountry.COHESION_FEDERATION_MEMBER_CORRECT_CULTURE = 0.1	--相同文化的部落成员所提供的部落凝聚力
NDefines.NCountry.COHESION_FEDERATION_MEMBER_STRONGER = -0.40	--实力强过部落首领的部落成员所提供的部落凝聚力
NDefines.NCountry.COHESION_FEDERATION_MEMBER_STRONGER_WRONG_CULTURE = -0.20	--实力强过部落首领且不同文化组的部落成员所提供的部落凝聚力
NDefines.NCountry.COHESION_FEDERATION_SAME_CULTURE_MEMBERS_BONUS_NUMBER = 5	--需要多少同一文化组成员才会提供部落凝聚力修正
NDefines.NCountry.COHESION_FEDERATION_SAME_CULTURE_MEMBERS_BONUS_MODIFIER = 0.5	--在满足COHESION_FEDERATION_SAME_CULTURE_MEMBERS_BONUS_NUMBER后额外提供的部落修正
NDefines.NCountry.COHESION_NEIGHBOURING_COLONIZER = 0.00	--在与殖民者接壤后提供的部落凝聚力
NDefines.NCountry.COHESION_FEDERATION_ADVANCEMENT = -0.05	--每一个部落革新所提供的部落凝聚力

NDefines.NCountry.FEDERATION_DESIRABILITY_WRONG_CULTURE_GROUP = -100  --不同文化组想要加入部落联盟的票数改变 
NDefines.NCountry.FEDERATION_DESIRABILITY_SAME_CULTURE = 100  --相同文化想要加入部落联盟的票数 
NDefines.NCountry.FEDERATION_DESIRABILITY_SAME_CULTURE_GROUP = 20  --相同文化组但不同文化想要加入部落联盟的票数改变 
NDefines.NCountry.FEDERATION_DESIRABILITY_LAND_BALANCE_MULTIPLIER = 20.0  --陆军实力对想要加入部落联盟的修正 
NDefines.NCountry.FEDERATION_DESIRABILITY_STRONGER_THAN_LEADER_MALUS = -20  --被邀请国家如果比邀请人陆军实力更强大则所获得的票数改变