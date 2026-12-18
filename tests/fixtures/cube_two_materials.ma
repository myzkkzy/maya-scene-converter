//Maya ASCII 2026 scene
//Name: cube_two_materials.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// The default "top" camera is placed as Maya saves it with Y up (ADR 0017).
// The 1x1x1 cube of cube.ma with two materials assigned per face:
// faces 0-2 (front, top, back) use "red", faces 3-5 (bottom, right, left) use "blue".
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
createNode transform -n "pCube1";
createNode mesh -n "pCube1Shape" -p "pCube1";
	setAttr -k off ".v";
	setAttr ".vir" yes;
	setAttr ".vif" yes;
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 14 ".uvst[0].uvsp[0:13]" -type "float2" 0.375 0 0.625 0 0.375 0.25
		 0.625 0.25 0.375 0.5 0.625 0.5 0.375 0.75 0.625 0.75 0.375 1 0.625 1 0.875 0
		 0.875 0.25 0.125 0 0.125 0.25;
	setAttr ".cuvs" -type "string" "map1";
	setAttr ".dcc" -type "string" "Ambient+Diffuse";
	setAttr -s 8 ".vt[0:7]"  -0.5 -0.5 0.5 0.5 -0.5 0.5 -0.5 0.5 0.5 0.5 0.5 0.5
		 -0.5 0.5 -0.5 0.5 0.5 -0.5 -0.5 -0.5 -0.5 0.5 -0.5 -0.5;
	setAttr -s 12 ".ed[0:11]"  0 1 0 2 3 0 4 5 0 6 7 0 0 2 0 1 3 0 2 4 0 3 5 0
		 4 6 0 5 7 0 6 0 0 7 1 0;
	setAttr -s 6 -ch 24 ".fc[0:5]" -type "polyFaces" 
		f 4 0 5 -2 -5
		mu 0 4 0 1 3 2
		f 4 1 7 -3 -7
		mu 0 4 2 3 5 4
		f 4 2 9 -4 -9
		mu 0 4 4 5 7 6
		f 4 3 11 -1 -11
		mu 0 4 6 7 9 8
		f 4 -12 -10 -8 -6
		mu 0 4 1 10 11 3
		f 4 10 4 6 8
		mu 0 4 12 0 2 13;
	setAttr ".cd" -type "dataPolyComponent" Index_Data Edge 0 ;
	setAttr ".cvd" -type "dataPolyComponent" Index_Data Vertex 0 ;
	setAttr ".pd[0]" -type "dataPolyComponent" Index_Data UV 0 ;
	setAttr ".hfd" -type "dataPolyComponent" Index_Data Face 0 ;
	setAttr -s 2 ".iog[0].og";
	setAttr ".iog[0].og[0].gcl" -type "componentList" 1 "f[0:2]";
	setAttr ".iog[0].og[1].gcl" -type "componentList" 2 "f[3]" "f[4:5]";
select -ne :time1;
	setAttr ".o" 1;
	setAttr ".unw" 1;
createNode lambert -n "red";
	setAttr ".c" -type "float3" 1 0 0 ;
createNode shadingEngine -n "redSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode materialInfo -n "materialInfo1";
createNode lambert -n "blue";
	setAttr ".c" -type "float3" 0 0 1 ;
createNode shadingEngine -n "blueSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode materialInfo -n "materialInfo2";
createNode groupId -n "groupId1";
	setAttr ".ihi" 0;
createNode groupId -n "groupId2";
	setAttr ".ihi" 0;
connectAttr "groupId1.id" "pCube1Shape.iog.og[0].gid";
connectAttr "redSG.mwc" "pCube1Shape.iog.og[0].gco";
connectAttr "groupId2.id" "pCube1Shape.iog.og[1].gid";
connectAttr "blueSG.mwc" "pCube1Shape.iog.og[1].gco";
connectAttr "red.oc" "redSG.ss";
connectAttr "pCube1Shape.iog.og[0]" "redSG.dsm" -na;
connectAttr "groupId1.msg" "redSG.gn" -na;
connectAttr "redSG.msg" "materialInfo1.sg";
connectAttr "red.msg" "materialInfo1.m";
connectAttr "blue.oc" "blueSG.ss";
connectAttr "pCube1Shape.iog.og[1]" "blueSG.dsm" -na;
connectAttr "groupId2.msg" "blueSG.gn" -na;
connectAttr "blueSG.msg" "materialInfo2.sg";
connectAttr "blue.msg" "materialInfo2.m";
// End of cube_two_materials.ma
