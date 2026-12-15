"""Search regressions at the structural solver's public request boundary."""

import copy
import itertools
import json

import numpy as np
import pytest

from test_solver import output_mesh, solver


@pytest.fixture
def cantilever():
    # Exact captured triangles and settings from the 200-cell comparison case.
    return {
        "schemaVersion": 1,
        "mesh": {
            "vertices": list(itertools.chain.from_iterable(itertools.product((-50, 50), (-25, 25), (-20, 20)))),
            "indices": [1, 3, 0, 4, 1, 0, 0, 3, 2, 2, 4, 0, 1, 7, 3, 5, 1, 4,
                        5, 7, 1, 3, 7, 2, 6, 4, 2, 2, 7, 6, 6, 5, 4, 7, 5, 6],
        },
        "material": {"youngModulusMpa": 2000, "poissonRatio": 0.35, "yieldStrengthMpa": 40, "densityKgM3": 1200},
        "safetyFactor": 2,
        "maxDisplacementMm": 1,
        "cellSizeMm": 10,
        "supports": [{"kind": "surface", "triangleIndices": [0, 2], "depthMm": 10}],
        "loadCases": [{"name": "bending", "region": {"kind": "surface", "triangleIndices": [10, 11], "depthMm": 10},
                       "forceN": [0, 0, -10]}],
        "preserveRegions": [],
        "maxIterations": 12,
        "objective": {"kind": "maximize-stiffness", "retainedMassFraction": 0.5},
        "fdm": {"buildDirection": "+z", "supportMode": "allowed", "minFeatureSizeMm": 1.2,
                "layerHeightMm": 0.2, "maxOverhangAngleDeg": 45},
    }


def beso_settings():
    return {"kind": "beso", "volumeFraction": 0.5, "filterRadiusMm": 20, "evolutionRate": 0.15}


def assert_verified_cantilever(result, request):
    assert result["initialCellCount"] == 200
    assert result["optimized"]["volumeMm3"] == 1000 * result["finalCellCount"]
    assert result["optimized"]["safetyFactor"] >= request["safetyFactor"]
    assert result["optimized"]["maxDisplacementMm"] <= request["maxDisplacementMm"]
    assert result["fdm"]["optimized"]["minFeatureSizeBoundMm"] >= request["fdm"]["minFeatureSizeMm"]
    mesh = output_mesh(result)
    assert mesh.is_watertight and mesh.is_winding_consistent and mesh.is_volume
    assert mesh.volume == pytest.approx(result["optimized"]["volumeMm3"])
    assert np.all(mesh.vertices >= [-50, -25, -20]) and np.all(mesh.vertices <= [50, 25, 20])
    for x in (-50, 50):
        # Both captured boundary planes retain their entire load/support areas.
        face_mask = np.all(mesh.triangles[:, :, 0] == x, axis=1)
        assert mesh.area_faces[face_mask].sum() == pytest.approx(2000)


def test_greedy_cantilever_removes_more_than_the_failed_ranked_prefix(cantilever):
    result = solver.solve(cantilever)
    # The original algorithm could not continue after its first eight cells.
    assert 100 <= result["finalCellCount"] < 192
    assert result["evaluations"] <= 2 + 12 * result["iterations"]
    assert_verified_cantilever(result, cantilever)


def test_beso_reaches_cantilever_target_and_restores_cells_in_verified_solids(cantilever, monkeypatch):
    cantilever["algorithm"] = beso_settings()
    cantilever["includeVoxelGrid"] = True
    before = copy.deepcopy(cantilever)
    evaluate = solver._evaluate
    evaluations = []

    def trace(cells, *args, **options):
        metrics, energy, mesh = evaluate(cells, *args, **options)
        assert options.get("relative_modulus") is None
        evaluations.append((options["phase"], {tuple(cell) for cell in cells}, metrics))
        return metrics, energy, mesh

    monkeypatch.setattr(solver, "_evaluate", trace)
    result = solver.solve(cantilever)
    assert_verified_cantilever(result, cantilever)
    evidence = result["algorithm"]
    assert result["termination"] == "target-mass-reached"
    assert evidence["kind"] == "beso" and evidence["settings"] == beso_settings()
    assert evidence["targetStatus"] == result["objective"]["targetStatus"] == "reached"
    assert evidence["targetCellCount"] == evidence["achievedCellCount"] == result["finalCellCount"] == 100
    assert 1 <= evidence["evolutionIterations"] == result["iterations"] <= 12
    assert 1 <= evidence["projectionEvaluations"] <= result["iterations"] * 12
    assert result["evaluations"] == 2 + evidence["projectionEvaluations"]

    _, occupied, baseline = evaluations[0]
    compliance = baseline["cases"][0]["complianceNmm"]
    first_target_compliance = None
    restored = set()
    for phase, cells, metrics in evaluations[1:-1]:
        assert phase == "candidate"
        assert 100 <= len(cells) <= len(occupied)
        assert metrics["safetyFactor"] >= 2 and metrics["maxDisplacementMm"] <= 1
        trial_compliance = metrics["cases"][0]["complianceNmm"]
        if len(cells) < len(occupied) or trial_compliance < compliance:
            restored.update(cells - occupied)
            occupied, compliance = cells, trial_compliance
            if len(cells) == 100 and first_target_compliance is None:
                first_target_compliance = compliance

    phase, final_cells, final_metrics = evaluations[-1]
    assert phase == "final"
    assert final_cells == occupied == {tuple(cell) for cell in result["voxelGrid"]["cells"]}
    assert final_metrics == result["optimized"]
    assert 0 < len(restored) == evidence["reintroducedCellCount"] <= 200
    assert compliance < first_target_compliance
    assert cantilever == before
    assert solver.solve(cantilever) == result


def test_beso_rejects_search_projections_below_relative_performance(cantilever):
    cantilever["algorithm"] = beso_settings()
    cantilever["relativePerformance"] = {"minStiffnessFraction": 1, "minStrengthFraction": 1}
    result = solver.solve(cantilever)
    assert result["status"] == "no-improvement"
    assert result["termination"] == "constraints-or-topology"
    assert result["optimized"] == result["baseline"]
    assert result["algorithm"]["targetStatus"] == "not-reached"
    assert result["algorithm"]["projectionEvaluations"] > 0
    assert result["algorithm"]["reintroducedCellCount"] == 0
    assert_verified_cantilever(result, cantilever)


def test_beso_honors_the_obstacle_excluded_grid_and_support_free_policy(cantilever):
    del cantilever["objective"]
    cantilever["algorithm"] = {**beso_settings(), "volumeFraction": 0.95}
    cantilever["includeVoxelGrid"] = True
    cantilever["fdm"]["supportMode"] = "forbidden"
    cantilever["obstacleRegions"] = [{"min": [-8, -23, 14], "max": [-2, -21, 16]}]
    cantilever["preserveRegions"] = [{"min": [-8, 21, 14], "max": [-2, 23, 16]}]
    result = solver.solve(cantilever)
    assert result["initialCellCount"] == 199
    assert result["finalCellCount"] < 199
    assert result["algorithm"]["targetCellCount"] == 190
    assert result["fdm"]["optimized"]["unsupportedAreaMm2"] == 0
    assert result["fdm"]["optimized"]["requiresSupports"] is False
    assert [4, 0, 3] not in result["voxelGrid"]["cells"]
    assert [4, 4, 3] in result["voxelGrid"]["cells"]


@pytest.mark.parametrize("blocker", ["iterations", "preserved"])
def test_beso_falls_back_to_baseline_without_a_free_iteration(cantilever, blocker):
    cantilever["algorithm"] = beso_settings()
    if blocker == "iterations":
        cantilever["maxIterations"] = 0
    else:
        cantilever["preserveRegions"] = [{"min": [-50, -25, -20], "max": [50, 25, 20]}]
    result = solver.solve(cantilever)
    assert result["optimized"] == result["baseline"]
    assert result["algorithm"]["targetStatus"] == "not-reached"
    assert result["algorithm"]["achievedCellCount"] == 200
    assert result["algorithm"]["evolutionIterations"] == result["iterations"] == 0
    assert result["algorithm"]["projectionEvaluations"] == 0
    assert result["evaluations"] == 2


def test_beso_failure_in_repeated_final_analysis_publishes_no_solid(cantilever, monkeypatch):
    cantilever["algorithm"] = beso_settings()
    cantilever["maxIterations"] = 1
    evaluate = solver._evaluate

    def violate_final_displacement(cells, *args, **options):
        metrics, energy, mesh = evaluate(cells, *args, **options)
        if options["phase"] == "final":
            assert len(cells) < 200
            metrics["maxDisplacementMm"] = 2
        return metrics, energy, mesh

    monkeypatch.setattr(solver, "_evaluate", violate_final_displacement)
    response = json.loads(solver.solve_json(json.dumps(cantilever)))
    assert response["ok"] is False
    assert response["error"]["code"] == "final-verification-failed"
    assert "result" not in response


@pytest.mark.parametrize("key,value", [("evolutionRate", 0.009), ("evolutionRate", 0.501),
                                      ("evolutionRate", True), ("evolutionRate", float("nan")),
                                      ("volumeFraction", 0.6), ("filterRadiusMm", 9.99), ("penalty", 3)])
def test_invalid_beso_settings_fail_at_the_python_boundary(cantilever, key, value):
    cantilever["algorithm"] = {**beso_settings(), key: value}
    response = json.loads(solver.solve_json(json.dumps(cantilever)))
    assert response["ok"] is False
    assert response["error"]["code"] == "invalid-input"
    assert "result" not in response
