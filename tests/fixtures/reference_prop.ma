//Maya ASCII 2026 scene
//Name: reference_prop.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// Referenced by reference_scene.ma: a square "tile" 1 unit above its group
// "prop", with the red lambert "propMat".
requires maya "2026";
currentUnit -l centimeter -a degree -t film;
createNode transform -s -n "top";
	setAttr ".v" no;
	setAttr ".t" -type "double3" 0 1000.1 0 ;
	setAttr ".r" -type "double3" -90 0 0 ;
createNode camera -s -n "topShape" -p "top";
	setAttr ".o" yes;
createNode transform -n "prop";
createNode transform -n "tile" -p "prop";
	setAttr ".t" -type "double3" 0 1 0 ;
createNode mesh -n "tileShape" -p "tile";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 4 ".uvst[0].uvsp[0:3]" -type "float2" 0 0 1 0 1 1 0 1;
	setAttr -s 4 ".vt[0:3]"  0 0 0 1 0 0 1 0 -1 0 0 -1;
	setAttr -s 4 ".ed[0:3]"  0 1 0 1 2 0 2 3 0 3 0 0;
	setAttr -s 1 -ch 4 ".fc[0]" -type "polyFaces" 
		f 4 0 1 2 3
		mu 0 4 0 1 2 3;
createNode lambert -n "propMat";
	setAttr ".dc" 1;
	setAttr ".c" -type "float3" 1 0 0 ;
createNode shadingEngine -n "propSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
select -ne :time1;
	setAttr ".o" 1;
connectAttr "propMat.oc" "propSG.ss";
connectAttr "tileShape.iog" "propSG.dsm" -na;
connectAttr "propSG.pa" ":renderPartition.st" -na;
// End of reference_prop.ma
