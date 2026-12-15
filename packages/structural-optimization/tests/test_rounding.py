"""Geometry and repeated FEM fixtures for rounded design snapshots."""

import importlib.util
import itertools
from pathlib import Path

import numpy as np
import pytest
import trimesh


@pytest.fixture(scope="module")
def solver():
    src = Path(__file__).parents[1] / "src"
    spec = importlib.util.spec_from_file_location("rounded_structural_solver", src / "solver.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    script = src / "rounding.py"
    exec(compile(script.read_text(), str(script), "exec"), vars(module))
    return module


def beam(solver, *, origin=(0, 0, 0), size=1, notched=False, preserve=False):
    cells = np.array(list(itertools.product(range(6), range(2), range(2))))
    if notched:
        cells = cells[np.any(cells != [3, 1, 1], axis=1)]
    origin = np.asarray(origin, dtype=float)
    hi = origin + np.array([6, 2, 2]) * size
    support = {"min": origin.tolist(), "max": [origin[0], hi[1], hi[2]]}
    load = {"min": [hi[0], origin[1], origin[2]], "max": hi.tolist()}
    preserve_point = (origin + np.array([2.5, 0.5, 0.5]) * size).tolist()
    request = {"supports": [support], "preserveRegions": ([{"min": preserve_point, "max": preserve_point}] if preserve else []),
               "loadCases": [{"name": "axial", "region": load, "forceN": [10, 0, 0]},
                             {"name": "compound", "region": load, "forceN": [15, 0, 0],
                              "additionalLoads": [{"region": load, "forceN": [5, 0, 0]}]}]}
    mesh, nodes = solver._hex_mesh(cells, origin, size)
    source = solver._surface(mesh)
    fixed, loads, protected = solver._conditions(request, mesh, nodes, cells, size, source, None)
    return cells, protected, origin, size, (1000, 0, 100), fixed, loads, 1000


def test_rounded_mesh_preserves_protected_regions_and_stays_within_notched_design(solver):
    inputs = beam(solver, notched=True, preserve=True)
    cells, _, origin, cell_size, _, _, _, density = inputs
    metrics, surface, _ = solver._round_design(*inputs, None, None)
    assert surface.is_watertight and surface.is_winding_consistent and surface.is_volume
    assert 0 < surface.volume < len(cells)
    assert metrics["volumeMm3"] == pytest.approx(surface.volume, rel=1e-10)
    assert metrics["massKg"] == pytest.approx(surface.volume * density * 1e-9, rel=1e-10)

    triangles = (surface.triangles - origin) / cell_size
    lows, highs = triangles.min(axis=1), triangles.max(axis=1)
    in_cells = ((lows[:, None] >= cells[None] - 1e-12) &
                (highs[:, None] <= cells[None] + 1 + 1e-12)).all(axis=2)
    assert np.all(in_cells.any(axis=1))  # This also excludes the absent notch cell.
    for level in (0, 6):
        end = np.all(triangles[:, :, 0] == level, axis=1)
        assert surface.area_faces[end].sum() == pytest.approx(4)
        assert np.all(triangles[end] == np.rint(triangles[end]))
    preserved_cell = in_cells[:, np.flatnonzero(np.all(cells == [2, 0, 0], axis=1))[0]]
    for axis in (1, 2):
        preserved_face = preserved_cell & np.all(triangles[:, :, axis] == 0, axis=1)
        assert surface.area_faces[preserved_face].sum() == pytest.approx(1)
        assert np.all(triangles[preserved_face] == np.rint(triangles[preserved_face]))
    normals = np.abs(surface.face_normals)
    assert np.count_nonzero(np.sum(normals > 1e-4, axis=1) > 1) > 20


def test_rounded_solid_repeats_elasticity_with_same_compound_resultant(solver):
    inputs = beam(solver, origin=(132, -15.25, 16.75), size=0.8)
    cells, _, origin, size, parameters, fixed, loads, density = inputs
    baseline, _, _ = solver._evaluate(cells, origin, size, parameters, fixed, loads, density, None)
    metrics, surface, _ = solver._round_design(*inputs, None, None)
    first, compound = metrics["cases"]
    assert [first["name"], compound["name"]] == ["axial", "compound"]
    for key in ("maxVonMisesMpa", "maxDisplacementMm", "complianceNmm"):
        assert 1.001 < first[key] / baseline["cases"][0][key] < 1.15
    assert compound["maxVonMisesMpa"] == pytest.approx(2 * first["maxVonMisesMpa"], rel=1e-8)
    assert compound["maxDisplacementMm"] == pytest.approx(2 * first["maxDisplacementMm"], rel=1e-8)
    assert compound["complianceNmm"] == pytest.approx(4 * first["complianceNmm"], rel=1e-8)
    assert metrics["safetyFactor"] == pytest.approx(parameters[2] / compound["maxVonMisesMpa"])
    assert metrics["volumeMm3"] == pytest.approx(surface.volume, rel=1e-10)


def fdm_context(solver, inputs, *, policy="allowed", minimum=1.5):
    cells, _, origin, size, *_ = inputs
    settings = {"buildDirection": "+z", "supportMode": policy, "minFeatureSizeMm": minimum,
                "layerHeightMm": 0.2, "maxOverhangAngleDeg": 45}
    return solver._fdm_context(settings, cells, origin, size)


def test_rounded_fdm_feature_bound_retains_full_inner_cubes(solver):
    inputs = beam(solver, origin=(10000.25, 20.25, -10000.25), size=0.8)
    context = fdm_context(solver, inputs, minimum=1.4)
    _, surface, bound = solver._round_design(*inputs, context, None)
    assert 1.4 <= bound < 1.6
    origin, size = inputs[2:4]
    offsets = np.array(list(itertools.product((-0.499, 0.499), repeat=3))) * bound
    cube_vertices = np.vstack([origin + np.array([start + 1, 1, 1]) * size + offsets for start in range(5)])
    captured = trimesh.Trimesh(surface.vertices.astype(np.float32), surface.faces, process=False)
    for result in (surface, captured):
        inside = solver.contains_points(solver._RayIntersector(result), cube_vertices,
                                        check_direction=[0.811107, 0.324443, 0.486664])
        assert inside.all()


@pytest.mark.parametrize("policy,minimum,reason", [("forbidden", 1.5, "Supports allowed"),
                                                   ("allowed", 2, "minimum-feature margin")])
def test_rounding_can_decline_without_weakening_fdm_settings(solver, policy, minimum, reason):
    inputs = beam(solver)
    context = fdm_context(solver, inputs, policy=policy, minimum=minimum)
    assert solver._fdm_feasible(solver._fdm_metrics(inputs[0], inputs[2], inputs[3], context, None), context)
    with pytest.raises(solver.SolverError, match=reason) as failure:
        solver._round_design(*inputs, context, None)
    assert failure.value.code == "rounding-unavailable"


def test_rounding_rejects_all_protected_and_unprotected_loaded_faces(solver):
    cells, _, *inputs = beam(solver)
    with pytest.raises(solver.SolverError, match="no unprotected convex edges") as failure:
        solver._round_design(cells, {tuple(cell) for cell in cells}, *inputs, None, None)
    assert failure.value.code == "rounding-unavailable"
    with pytest.raises(solver.SolverError, match="changes a loaded exterior facet") as failure:
        solver._round_design(cells, {tuple(cell) for cell in cells if cell[0] == 0}, *inputs, None, None)
    assert failure.value.code == "boundary-condition-lost"


def test_rounded_solution_rejects_large_strain(solver):
    *inputs, loads, density = beam(solver)
    loads = [{**loads[0], "force": np.array([1000, 0, 0])}]
    with pytest.raises(solver.SolverError, match="small-strain regime") as failure:
        solver._round_design(*inputs, loads, density, None, None)
    assert failure.value.code == "small-strain-limit"


def test_rounding_failure_returns_only_the_previously_verified_voxel_mesh(solver, monkeypatch):
    from obstacle_fixtures import obstacle_bar

    request = obstacle_bar(2)
    request["fdm"] = {"supportMode": "allowed", "buildDirection": "+z", "minFeatureSizeMm": 0.5,
                      "layerHeightMm": 0.2, "maxOverhangAngleDeg": 45}
    original = solver.solve(request)
    assert original["status"] == "improved"

    def infeasible(*args):
        return {**original["optimized"], "maxDisplacementMm": 2}, None, 0.75
    monkeypatch.setattr(solver, "_round_design", infeasible)
    rounded = solver.solve(dict(request, roundEdges=True))
    assert rounded.pop("rounding")["status"] == "skipped"
    assert rounded == original
