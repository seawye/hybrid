scoreboard players get @s age
execute if score @s age matches 1.. run scoreboard players get @s age
execute if score @s age matches 0 run return fail
execute if entity @s[tag=plant] if score @s age matches 1 run return 1
