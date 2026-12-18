//Maya ASCII 2026 scene
//Name: two_joints_anim.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// The default "top" camera is placed as Maya saves it with Y up (ADR 0017).
// A group "character" holds two joints and a mesh skinned to them:
// - joint1 at (0, 1, 0); joint2 2 units along joint1's X, with jointOrient Z 90
// - bound with every rotation at 0 (bindPreMatrix = inverse of the world
//   matrices then), then joint1 rotated Z 30 (the pose in the file)
// - "body": a strip of 2 quads along X (6 vertices), deformed through the
//   intermediate mesh bodyShapeOrig; vertex x = 0 on joint1, x = 2 half and
//   half, x = 4 on joint2
// Animation, keys at frames 1 and 25 with linear tangents:
// - joint2 rotateZ 0 -> 90 degrees
// - character translateX 0 -> 24 (1 per frame); translateY stays 0
// - joint1 visibility (not baked: a warning)
// Playback range 1 to 30 (sceneConfigurationScriptNode), wider than the keys
requires maya "2026";
currentUnit -l centimeter -a degree -t film;
fileInfo "application" "maya";
fileInfo "product" "Maya 2026";
fileInfo "version" "2026";
createNode transform -s -n "top";
	setAttr ".v" no;
	setAttr ".t" -type "double3" 0 1000.1 0 ;
	setAttr ".r" -type "double3" -90 0 0 ;
createNode camera -s -n "topShape" -p "top";
	setAttr ".o" yes;
createNode transform -n "character";
createNode joint -n "joint1" -p "character";
	setAttr ".t" -type "double3" 0 1 0 ;
	setAttr ".r" -type "double3" 0 0 30 ;
	setAttr ".bps" -type "matrix" 1 0 0 0 0 1 0 0 0 0 1 0 0 1 0 1;
createNode joint -n "joint2" -p "joint1";
	setAttr ".t" -type "double3" 2 0 0 ;
	setAttr ".jo" -type "double3" 0 0 90 ;
	setAttr ".bps" -type "matrix" 0 1 0 0 -1 0 0 0 0 0 1 0 2 1 0 1;
createNode transform -n "body" -p "character";
createNode mesh -n "bodyShape" -p "body";
	setAttr -k off ".v";
	setAttr ".vir" yes;
	setAttr ".vif" yes;
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr ".cuvs" -type "string" "map1";
createNode mesh -n "bodyShapeOrig" -p "body";
	setAttr -k off ".v";
	setAttr ".io" yes;
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 6 ".uvst[0].uvsp[0:5]" -type "float2" 0 0 0.5 0 1 0 0 1 0.5 1 1 1;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 6 ".vt[0:5]"  0 0.5 0.5 2 0.5 0.5 4 0.5 0.5 0 1.5 0.5 2 1.5 0.5 4 1.5 0.5;
	setAttr -s 7 ".ed[0:6]"  0 1 0 1 2 0 3 4 0 4 5 0 0 3 0 1 4 1 2 5 0;
	setAttr -s 2 -ch 8 ".fc[0:1]" -type "polyFaces" 
		f 4 0 5 -3 -5
		mu 0 4 0 1 4 3
		f 4 1 6 -4 -6
		mu 0 4 1 2 5 4;
createNode skinCluster -n "skinCluster1";
	setAttr -s 6 ".wl";
	setAttr ".wl[0:5].w"
		1 0 1
		2 0 0.5 1 0.5
		1 1 1
		1 0 1
		2 0 0.5 1 0.5
		1 1 1;
	setAttr -s 2 ".pm";
	setAttr ".pm[0]" -type "matrix" 1 0 0 0 0 1 0 0 0 0 1 0 0 -1 0 1;
	setAttr ".pm[1]" -type "matrix" 0 -1 0 0 1 0 0 0 0 0 1 0 -1 2 0 1;
	setAttr ".gm" -type "matrix" 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1;
	setAttr -s 2 ".ma";
	setAttr -s 2 ".dpf[0:1]"  4 4;
	setAttr ".mmi" yes;
	setAttr ".mi" 5;
	setAttr ".ucm" yes;
createNode animCurveTA -n "joint2_rotateZ";
	setAttr ".tan" 2;
	setAttr ".wgt" no;
	setAttr -s 2 ".ktv[0:1]"  1 0 25 90;
createNode animCurveTL -n "character_translateX";
	setAttr ".tan" 2;
	setAttr ".wgt" no;
	setAttr -s 2 ".ktv[0:1]"  1 0 25 24;
createNode animCurveTL -n "character_translateY";
	setAttr ".tan" 2;
	setAttr ".wgt" no;
	setAttr -s 2 ".ktv[0:1]"  1 0 25 0;
createNode animCurveTU -n "joint1_visibility";
	setAttr ".tan" 9;
	setAttr ".wgt" no;
	setAttr -s 2 ".ktv[0:1]"  1 1 25 1;
	setAttr -s 2 ".kot[0:1]"  5 5;
select -ne :time1;
	setAttr ".o" 1;
	setAttr ".unw" 1;
select -ne :initialShadingGroup;
	setAttr ".ro" yes;
createNode script -n "sceneConfigurationScriptNode";
	setAttr ".b" -type "string" "playbackOptions -min 1 -max 30 -ast 1 -aet 40 ";
	setAttr ".st" 6;
connectAttr "joint1.s" "joint2.is";
connectAttr "skinCluster1.og[0]" "bodyShape.i";
connectAttr "bodyShapeOrig.w" "skinCluster1.ip[0].ig";
connectAttr "joint1.wm" "skinCluster1.ma[0]";
connectAttr "joint2.wm" "skinCluster1.ma[1]";
connectAttr "joint1.liw" "skinCluster1.lw[0]";
connectAttr "joint2.liw" "skinCluster1.lw[1]";
connectAttr "joint1.obcc" "skinCluster1.ifcl[0]";
connectAttr "joint2.obcc" "skinCluster1.ifcl[1]";
connectAttr "joint2_rotateZ.o" "joint2.rz";
connectAttr "character_translateX.o" "character.tx";
connectAttr "character_translateY.o" "character.ty";
connectAttr "joint1_visibility.o" "joint1.v";
connectAttr "bodyShape.iog" ":initialShadingGroup.dsm" -na;
// End of two_joints_anim.ma
